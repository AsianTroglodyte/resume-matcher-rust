#!/usr/bin/env bash
set -euo pipefail

BLOB_URL="$1"
RELEASE_VERSION="$2"
MIGRATE_FLAG="${3:-}"

source /etc/resume-matcher/bootstrap.env
TOKEN="$(curl -fsS -H 'Metadata: true' "http://169.254.169.254/metadata/identity/oauth2/token?api-version=2018-02-01&resource=https%3A%2F%2Fstorage.azure.com%2F&client_id=${AZURE_CLIENT_ID}" | jq -r '.access_token')"
curl -fsS -H "Authorization: Bearer ${TOKEN}" -H 'x-ms-version: 2021-08-06' "${BLOB_URL}" -o /tmp/release.tar.gz

mkdir -p /opt/resume-matcher/app
tar xzf /tmp/release.tar.gz -C /opt/resume-matcher/app

sed -i '/^APP_VERSION=/d' /etc/resume-matcher/bootstrap.env
echo "APP_VERSION=${RELEASE_VERSION}" >> /etc/resume-matcher/bootstrap.env

if ! bash /opt/resume-matcher/app/deploy/setup-vm.sh --prebuilt ${MIGRATE_FLAG}; then
    echo "Deployment health check failed, rolling back..." >&2
    bash /opt/resume-matcher/app/deploy/rollback-vm.sh
    exit 1
fi
