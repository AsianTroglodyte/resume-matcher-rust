#!/usr/bin/env bash
set -euo pipefail

# Provision/update a Standard_B2pts_v2 Ubuntu 24.04 Arm64 VM from /opt/resume-matcher/app.
# Usage: sudo bash deploy/setup-vm.sh [--migrate]

RUN_MIGRATIONS="false"
PREBUILT="false"
for arg in "$@"; do
    case "${arg}" in
        --migrate) RUN_MIGRATIONS="true" ;;
        --prebuilt) PREBUILT="true" ;;
    esac
done

APP_DIR="/opt/resume-matcher/app"
BIN_DIR="/opt/resume-matcher/bin"
BOOTSTRAP_ENV="/etc/resume-matcher/bootstrap.env"

export DEBIAN_FRONTEND=noninteractive

# 1. Ensure 2 GiB swap exists on 1 GiB RAM Standard_B2pts_v2 VMs.
if [[ ! -f /swapfile ]]; then
    fallocate -l 2G /swapfile
    chmod 600 /swapfile
    mkswap /swapfile
    swapon /swapfile
    if ! grep -q '^/swapfile ' /etc/fstab; then
        echo '/swapfile none swap sw 0 0' >> /etc/fstab
    fi
fi

# 2. System dependencies + Node 24 (required by vite-plus engines).
apt-get update -qq
apt-get install -y -qq --no-install-recommends \
    ca-certificates curl jq git build-essential pkg-config libssl-dev \
    nginx openssl postgresql-client gnupg

if ! command -v node >/dev/null 2>&1 || [[ "$(node -v | sed -E 's/^v([0-9]+).*/\1/')" -lt 22 ]]; then
    curl -fsSL https://deb.nodesource.com/setup_24.x | bash -
    apt-get install -y -qq nodejs
fi

# 3. Rust toolchain (only if compiling on VM) + uv for Python 3.14 eval-service.
if [[ "${PREBUILT}" != "true" || ! -x "${APP_DIR}/target/release/resume-matcher-rust" ]]; then
    if [[ ! -x /root/.cargo/bin/cargo ]]; then
        curl -fsSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable --profile minimal
    fi
fi
export PATH="/root/.cargo/bin:/root/.local/bin:${PATH}"

if ! command -v uv >/dev/null 2>&1; then
    curl -LsSf https://astral.sh/uv/install.sh | sh
fi
export PATH="/root/.local/bin:${PATH}"

# 4. Build frontend assets (if needed), Rust release binary, and Python eval-service venv.
cd "${APP_DIR}"
if [[ -f "${BOOTSTRAP_ENV}" ]]; then
    # shellcheck disable=SC1090
    source "${BOOTSTRAP_ENV}"
fi

if [[ "${PREBUILT}" != "true" || ! -f "${APP_DIR}/public/build/manifest.json" ]]; then
    npm ci --no-audit --no-fund
    npm run build
fi

if [[ "${PREBUILT}" != "true" || ! -x "${APP_DIR}/target/release/resume-matcher-rust" ]]; then
    CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}" cargo build --release --locked
fi

mkdir -p "${BIN_DIR}"
if [[ -x "${BIN_DIR}/resume-matcher-rust" ]]; then
    cp -f "${BIN_DIR}/resume-matcher-rust" "${BIN_DIR}/resume-matcher-rust.prev"
fi
cp -f "${APP_DIR}/target/release/resume-matcher-rust" "${BIN_DIR}/resume-matcher-rust.new"
mv -f "${BIN_DIR}/resume-matcher-rust.new" "${BIN_DIR}/resume-matcher-rust"
chmod 755 "${BIN_DIR}/resume-matcher-rust"
if [[ ! -x "${BIN_DIR}/resume-matcher-rust.prev" ]]; then
    cp -f "${BIN_DIR}/resume-matcher-rust" "${BIN_DIR}/resume-matcher-rust.prev"
fi

cd "${APP_DIR}/eval-service"
uv python install 3.14
uv sync --frozen --no-dev
cd "${APP_DIR}"

# 5. Install Key Vault secret loader, TLS check, Nginx reverse proxy, and systemd services.
install -m 0750 "${APP_DIR}/deploy/fetch-kv-secrets.sh" "${BIN_DIR}/fetch-kv-secrets.sh"
install -m 0755 "${APP_DIR}/deploy/check-tls-expiry.sh" /etc/cron.daily/check-tls-expiry

# Optional Tailscale VPN setup (NET-3): keep Azure DNS intact (--accept-dns=false).
if ! command -v tailscale >/dev/null 2>&1; then
    curl -fsSL https://tailscale.com/install.sh | sh
fi
printf "net.ipv4.ip_forward = 1\nnet.ipv6.conf.all.forwarding = 1\n" > /etc/sysctl.d/99-tailscale.conf
sysctl -p /etc/sysctl.d/99-tailscale.conf >/dev/null 2>&1 || true
systemctl enable --now tailscaled >/dev/null 2>&1 || true
install -m 0644 "${APP_DIR}/deploy/systemd/resume-matcher-eval.service" /etc/systemd/system/resume-matcher-eval.service
install -m 0644 "${APP_DIR}/deploy/systemd/resume-matcher-web.service" /etc/systemd/system/resume-matcher-web.service
install -m 0644 "${APP_DIR}/deploy/systemd/resume-matcher-worker.service" /etc/systemd/system/resume-matcher-worker.service

mkdir -p /etc/nginx/ssl
if [[ ! -s /etc/nginx/ssl/resume-matcher.crt || ! -s /etc/nginx/ssl/resume-matcher.key ]]; then
    openssl req -x509 -nodes -days 365 -newkey rsa:2048 \
        -keyout /etc/nginx/ssl/resume-matcher.key \
        -out /etc/nginx/ssl/resume-matcher.crt \
        -subj "/CN=resume-matcher.local"
    chmod 600 /etc/nginx/ssl/resume-matcher.key
fi

install -m 0644 "${APP_DIR}/deploy/nginx-resume-matcher.conf" /etc/nginx/sites-available/resume-matcher
ln -sf /etc/nginx/sites-available/resume-matcher /etc/nginx/sites-enabled/resume-matcher
rm -f /etc/nginx/sites-enabled/default
nginx -t

# 6. Fetch secrets to tmpfs and optionally run Postgres migrations.
"${BIN_DIR}/fetch-kv-secrets.sh"

if grep -q '^TAILSCALE_AUTH_KEY=' /run/resume-matcher/app.env; then
    TS_STATE="$(tailscale status --json 2>/dev/null | jq -r '.BackendState // ""' || true)"
    if [[ "${TS_STATE}" != "Running" ]]; then
        TS_KEY="$(grep '^TAILSCALE_AUTH_KEY=' /run/resume-matcher/app.env | cut -d= -f2-)"
        tailscale up --auth-key="${TS_KEY}" --ssh --advertise-routes=10.0.0.0/16,10.1.0.0/16 --accept-dns=false || true
    fi
fi

if [[ "${RUN_MIGRATIONS}" == "true" ]]; then
    set -a
    # shellcheck disable=SC1091
    source /run/resume-matcher/app.env
    set +a
    "${BIN_DIR}/resume-matcher-rust" migrate --force
fi

# 7. Restart services and verify local health check.
systemctl daemon-reload
systemctl enable resume-matcher-eval resume-matcher-web resume-matcher-worker nginx
systemctl restart resume-matcher-eval
systemctl restart resume-matcher-web
systemctl restart resume-matcher-worker
systemctl reload nginx || systemctl restart nginx

for i in $(seq 1 20); do
    if curl -fsS http://127.0.0.1:8080/up >/dev/null 2>&1; then
        echo "Health check passed (/up HTTP 200)"
        exit 0
    fi
    sleep 2
done

echo "Health check failed after restart" >&2
systemctl status resume-matcher-web --no-pager >&2 || true
exit 1
