#!/usr/bin/env bash
set -euo pipefail

BIN_DIR="/opt/resume-matcher/bin"
if [[ ! -x "${BIN_DIR}/resume-matcher-rust.prev" ]]; then
    echo "No previous binary ${BIN_DIR}/resume-matcher-rust.prev found to roll back to." >&2
    exit 1
fi

cp -f "${BIN_DIR}/resume-matcher-rust.prev" "${BIN_DIR}/resume-matcher-rust.rollback"
mv -f "${BIN_DIR}/resume-matcher-rust.rollback" "${BIN_DIR}/resume-matcher-rust"
chmod 755 "${BIN_DIR}/resume-matcher-rust"

systemctl restart resume-matcher-web
systemctl restart resume-matcher-worker

for i in $(seq 1 15); do
    if curl -fsS http://127.0.0.1:8080/up >/dev/null 2>&1; then
        echo "Rollback succeeded and /up passed."
        exit 0
    fi
    sleep 2
done

echo "Rollback health check failed" >&2
exit 1
