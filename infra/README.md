# Azure Infrastructure & Deployment (`infra/`)

Modular Bicep Infrastructure-as-Code deploying **Resume Matcher (Rust + Python `eval-service`)** into Azure.

## Topology Summary

- **Compute & Edge (`eastus`):**
  - `vnet-rm-<env>-eus` (`10.0.0.0/16`): `snet-web` (`10.0.1.0/24`), `snet-app` (`10.0.2.0/24`, Service Endpoints for Storage & Key Vault), `snet-db-reserved` (`10.0.3.0/24`), `AzureBastionSubnet` (`10.0.4.0/26`).
  - `lb-rm-<env>-eus` (Standard Public Load Balancer + Static PIP DNS `resumematcher-sau-<env>.eastus.cloudapp.azure.com`), probing `HTTP :80/up` and forwarding `:80` and `:443`.
  - `2× Standard_B2pts_v2` (Arm64, Ubuntu 24.04 LTS, Zones `1` & `2`) behind default-deny NSGs (`nsg-rm-app-<env>`), running Nginx reverse proxy (`:80`/`:443`), `resume-matcher-web` (`127.0.0.1:8080`), `resume-matcher-worker`, and `resume-matcher-eval` (`127.0.0.1:8001`).
  - `bas-rm-<env>-eus` (Azure Bastion `Developer` SKU), plus **Tailscale WireGuard VPN** (`--ssh`, `--advertise-routes=10.0.0.0/16,10.1.0.0/16`) configured on both VMs for zero-public-SSH operator access across peered VNets.
- **Database (`centralus`, VNet-peered to `eastus`):**
  - Azure PostgreSQL Flexible Server `Standard_B1ms` (Postgres 16, `32 GiB`, 7-day Geo-Redundant Backup) in delegated subnet `10.1.1.0/24` with `publicNetworkAccess: Disabled` and shared Private DNS Zone (`pdz-rm-pg-<env>.postgres.database.azure.com`).
  - Placed in `centralus` via bidirectional VNet peering (`eastus` ↔ `centralus`) because the subscription allows `Standard_B2pts_v2` quota (`8` vCPUs) only in `eastus` while PostgreSQL Flexible Server provisioning is restricted in `eastus`.
- **Storage, Secrets, Monitoring & Backups (`eastus`):**
  - `strmresumes<env>01` (`StorageV2`, `Standard_GRS` → paired `westus`, Entra RBAC only / `allowSharedKeyAccess: false`, TLS 1.2+, blob versioning & 7-day soft delete).
  - `kv-rm-<env>-eus01` (Azure Key Vault, RBAC-enabled, purge protection, stores `app-key`, `db-url`, `openai-api-key`, `google-client-id`, `google-client-secret`, and optional `tailscale-auth-key`).
  - `law-rm-<env>-eus` (Log Analytics Workspace), Diagnostic Settings, Action Group, Metric Alerts (`CPU`, `DipAvailability`, `Postgres CPU/Storage`), `rsv-rm-<env>-eus`, and `bv-rm-<env>-eus`.

## Quick Commands

### 1. Validate & Deploy into an Empty Resource Group (`AUT-1` / `AUT-3`)
```bash
export PG_ADMIN_PASSWORD='<strong-password>'
export LARAVEL_APP_KEY="$(cargo run --quiet -- key:generate --show)"
export VM_SSH_PUBLIC_KEY="$(cat ~/.ssh/id_ed25519.pub)"
export AZURE_DEPLOYER_OBJECT_ID="$(az ad signed-in-user show --query id -o tsv)"

az group create -n rg-rm-prod-eus -l eastus
az deployment group create \
  --resource-group rg-rm-prod-eus \
  --template-file infra/main.bicep \
  --parameters infra/params/prod.bicepparam
```

### 2. Set Your OpenAI API Key (`SEC-3`)
```bash
az keyvault secret set \
  --vault-name kv-rm-prod-eus01 \
  --name openai-api-key \
  --value "sk-..."
```
Then restart `resume-matcher-eval` on both VMs (or wait for next deploy) so `/run/resume-matcher/app.env` refreshes from Key Vault.

### 3. Manual Rollback (`AUT-6`)
```bash
az vm run-command invoke \
  --resource-group rg-rm-prod-eus \
  --name vm-rm-prod-app-01 \
  --command-id RunShellScript \
  --scripts "bash /opt/resume-matcher/app/deploy/rollback-vm.sh"
```
