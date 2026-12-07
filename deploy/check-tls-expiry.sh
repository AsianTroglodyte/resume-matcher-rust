#!/usr/bin/env bash
set -euo pipefail

CERT_FILE="/etc/nginx/ssl/resume-matcher.crt"
if [[ ! -f "${CERT_FILE}" ]]; then
    exit 0
fi

END_DATE="$(openssl x509 -enddate -noout -in "${CERT_FILE}" | cut -d= -f2)"
END_EPOCH="$(date -d "${END_DATE}" +%s)"
NOW_EPOCH="$(date +%s)"
DAYS_LEFT="$(( (END_EPOCH - NOW_EPOCH) / 86400 ))"

logger -t resume-matcher-tls "Certificate expires on: ${END_DATE} (${DAYS_LEFT} days remaining)"
if [[ "${DAYS_LEFT}" -lt 21 ]]; then
    logger -p user.warning -t resume-matcher-tls "WARNING: TLS certificate has fewer than 21 days remaining (${DAYS_LEFT}d)"
fi
