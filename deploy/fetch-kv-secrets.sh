#!/usr/bin/env bash
set -euo pipefail

BOOTSTRAP_ENV="/etc/resume-matcher/bootstrap.env"
RUNTIME_DIR="/run/resume-matcher"
RUNTIME_ENV="${RUNTIME_DIR}/app.env"

if [[ -f "${BOOTSTRAP_ENV}" ]]; then
    # shellcheck disable=SC1090
    source "${BOOTSTRAP_ENV}"
fi

: "${KEY_VAULT_NAME:?KEY_VAULT_NAME must be set in bootstrap.env}"
: "${AZURE_STORAGE_ACCOUNT:?AZURE_STORAGE_ACCOUNT must be set in bootstrap.env}"
AZURE_STORAGE_CONTAINER="${AZURE_STORAGE_CONTAINER:-resumes}"
AZURE_CLIENT_ID="${AZURE_CLIENT_ID:-}"
APP_VERSION="${APP_VERSION:-dev}"

IMDS_URL="http://169.254.169.254/metadata/identity/oauth2/token?api-version=2018-02-01&resource=https%3A%2F%2Fvault.azure.net"
if [[ -n "${AZURE_CLIENT_ID}" ]]; then
    IMDS_URL="${IMDS_URL}&client_id=${AZURE_CLIENT_ID}"
fi

TOKEN="$(curl -fsS --max-time 10 -H 'Metadata: true' "${IMDS_URL}" | jq -r '.access_token')"

get_secret() {
    local secret_name="$1"
    curl -fsS --max-time 10 \
        -H "Authorization: Bearer ${TOKEN}" \
        "https://${KEY_VAULT_NAME}.vault.azure.net/secrets/${secret_name}?api-version=7.4" \
        | jq -r '.value // ""'
}

APP_KEY="$(get_secret app-key)"
DATABASE_URL="$(get_secret db-url)"
OPENAI_API_KEY="$(get_secret openai-api-key || true)"
TAILSCALE_AUTH_KEY="$(get_secret tailscale-auth-key 2>/dev/null || true)"
GOOGLE_CLIENT_ID="$(get_secret google-client-id 2>/dev/null || true)"
GOOGLE_CLIENT_SECRET="$(get_secret google-client-secret 2>/dev/null || true)"

mkdir -p "${RUNTIME_DIR}"
umask 077
cat > "${RUNTIME_ENV}" <<EOF
APP_NAME="Resume Matcher"
APP_ENV=production
APP_DEBUG=false
APP_KEY=${APP_KEY}
APP_URL=${APP_URL:-http://127.0.0.1}
APP_VERSION=${APP_VERSION}
LOG_CHANNEL=stderr
LOG_LEVEL=info
DB_CONNECTION=postgres
DATABASE_URL=${DATABASE_URL}
DB_MAX_CONNECTIONS=10
SESSION_DRIVER=database
CACHE_STORE=database
QUEUE_CONNECTION=database
FILESYSTEM_DISK=local
AZURE_STORAGE_ACCOUNT=${AZURE_STORAGE_ACCOUNT}
AZURE_STORAGE_CONTAINER=${AZURE_STORAGE_CONTAINER}
AZURE_CLIENT_ID=${AZURE_CLIENT_ID}
EVAL_SERVICE_URL=http://127.0.0.1:8001
EVAL_SERVICE_TIMEOUT=300
LLM_PROVIDER=${LLM_PROVIDER:-openai}
LLM_MODEL=${LLM_MODEL:-gpt-4.1}
EOF

if [[ -n "${OPENAI_API_KEY}" && "${OPENAI_API_KEY}" != "PLACEHOLDER_SET_IN_KEY_VAULT" ]]; then
    echo "OPENAI_API_KEY=${OPENAI_API_KEY}" >> "${RUNTIME_ENV}"
fi

if [[ -n "${TAILSCALE_AUTH_KEY}" ]]; then
    echo "TAILSCALE_AUTH_KEY=${TAILSCALE_AUTH_KEY}" >> "${RUNTIME_ENV}"
fi

if [[ -n "${GOOGLE_CLIENT_ID}" && -n "${GOOGLE_CLIENT_SECRET}" ]]; then
    echo "GOOGLE_CLIENT_ID=${GOOGLE_CLIENT_ID}" >> "${RUNTIME_ENV}"
    echo "GOOGLE_CLIENT_SECRET=${GOOGLE_CLIENT_SECRET}" >> "${RUNTIME_ENV}"
    echo "GOOGLE_REDIRECT_URI=${APP_URL%/}/auth/google/callback" >> "${RUNTIME_ENV}"
fi

chmod 0600 "${RUNTIME_ENV}"
