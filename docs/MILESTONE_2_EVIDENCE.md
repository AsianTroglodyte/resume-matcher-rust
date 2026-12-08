# Milestone 2 Build Complete — Evidence & Controls Mapping

Live resource group: **`rg-rm-prod-eus`** (`eastus` primary compute/network/security, `centralus` VNet-peered PostgreSQL, `westus` geo-redundant storage replication)  
Live endpoint: **`https://resumematcher-sau-eus.eastus.cloudapp.azure.com`** (`20.102.79.254`)  
Release tag: **`v1.0.0`**

---

## 1. Automation & Deployment (`AUT-1` to `AUT-7`)

- **`AUT-1` Infrastructure as Code:**
  - Modular Bicep in `infra/main.bicep` and `infra/modules/{network,security,storage,postgres,compute,monitoring,backup,policy}.bicep`, parameterized via `infra/params/prod.bicepparam` and `infra/params/staging.bicepparam`.
  - Verified clean compilation (`az bicep build --file infra/main.bicep`) and full resource group deployment (`deploy-prod-v6`, `provisioningState: Succeeded`).
- **`AUT-2` / `AUT-3` CI/CD & Environments:**
  - `.github/workflows/ci.yml` runs `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (against PostgreSQL 18 service container), `tsc --noEmit`, `vp check`, Vite production build, and `az bicep build`.
  - `.github/workflows/deploy.yml` builds an Arm64 release archive on `ubuntu-24.04-arm`, deploys `staging` (`rg-rm-stg-eus`, `AUT-3`), and promotes via a gated `production` job to `rg-rm-prod-eus`.
- **`AUT-4` / `AUT-7` Rolling Rollout & Versioning:**
  - Sequential rollout (`vm-rm-prod-app-01` → `/up` health check → `vm-rm-prod-app-02` → `/up` health check) with automatic rollback on failure.
  - `APP_VERSION` (`v1.0.0`) is surfaced at `GET /api/version` (`{"app_version":"v1.0.0","laravel":"0.2.0"}`) and in the dashboard footer (`resources/views/layouts/dashboard.html`).
- **`AUT-5` / `AUT-6` Patching Schedule & Snapshot Rollback:**
  - Automated weekly Linux patching window (`mc-rm-os-patch-prod`, `1Week Sunday`, `03:00 UTC`, `InGuestPatchMode: User`, `bypassPlatformSafetyChecksOnUserSchedule: true`) linked to both VMs (`patchMode: AutomaticByPlatform`).
  - Shared patching responsibility: Microsoft manages host hypervisor, managed PostgreSQL engine/OS, Key Vault, Storage, and Load Balancer; operator/Update Manager handles Ubuntu 24.04 VM OS packages + Rust/Python dependencies.
  - Pre-change OS disk snapshot **`snap-rm-prod-app01-pre-v1`** (`Succeeded`) created on `vm-rm-prod-app-01`, and **`deploy/rollback-vm.sh`** tested on both VMs (`Rollback succeeded and /up passed.`).

---

## 2. Network Security (`NET-2`, `NET-3`, `NET-5`, `NET-6`, `NET-7`)

- **`NET-2` Default-Deny NSGs on Every Subnet:**
  - `vnet-rm-prod-eus` (`10.0.0.0/16`): `snet-web` (`nsg-rm-web-prod`), `snet-app` (`nsg-rm-app-prod`), `snet-db-reserved` (`nsg-rm-reserved-prod`).
  - `vnet-rm-prod-db-centralus` (`10.1.0.0/16`): `snet-db` (`nsg-rm-db-prod`).
  - Every NSG ends with priority `4096` `DenyAll*Inbound` (`*` → `*`).
- **`NET-3` No Public Management Ports:**
  - VMs have private IPs only (`10.0.2.5`, `10.0.2.4`); public TCP probe on `20.102.79.254:22` timed out / blocked; management paths use Azure Bastion Developer (`bas-rm-prod-eus`), Azure VM Agent (`az vm run-command`), and Tailscale WireGuard VPN (`--ssh`, `--advertise-routes=10.0.0.0/16,10.1.0.0/16`, `--accept-dns=false`, optional `tailscale-auth-key` in Key Vault).
- **`NET-5` Custom & Private DNS:**
  - Public endpoint resolves at `resumematcher-sau-eus.eastus.cloudapp.azure.com` (plus Azure DNS zone `resumematcher.internal`).
  - PostgreSQL (`psql-rm-prod-cus-01.postgres.database.azure.com`) resolves privately through `pdz-rm-pg-prod.postgres.database.azure.com` linked to both `vnet-rm-prod-eus` and `vnet-rm-prod-db-centralus`.
- **`NET-6` HTTPS-Only + Valid CA Certificate + Expiry Monitoring:**
  - Nginx HTTP (`:80`) returns `301` redirect to `https://` for all user paths (keeping `/up` for LB probe and `/.well-known/acme-challenge/` for ACME renewals).
  - Valid Let's Encrypt certificate (`CN=resumematcher-sau-eus.eastus.cloudapp.azure.com`, Issuer `C=US, O=Let's Encrypt, CN=YE2`, valid `Dec 7 2026` – `Mar 7 2027`) installed on both VMs, with Certbot auto-renew and daily expiry logging via `/etc/cron.daily/check-tls-expiry` (`deploy/check-tls-expiry.sh`).
- **`NET-7` Reverse Proxy Filtering:**
  - Nginx on `:443` terminates TLS 1.2/1.3 and enforces rate limiting (`20r/s`, `burst=40`), `15m` body-size limit, HSTS, `X-Frame-Options: SAMEORIGIN`, `X-Content-Type-Options: nosniff`, and `Referrer-Policy`.

---

## 3. Identity, Secrets, Encryption & Governance (`SEC-2` to `SEC-9`)

- **`SEC-2` Encryption at Rest & Transit:** Azure Storage SSE + TLS 1.2+ + `allowSharedKeyAccess: false`; PostgreSQL SSE + `sslmode=require`; OS disk SSE; HTTPS TLS 1.2/1.3 edge.
- **`SEC-3` Key Vault & Managed Identity:** `kv-rm-prod-eus01` (RBAC + soft delete + purge protection) holds `app-key`, `db-url`, `openai-api-key`, `google-client-id`, and `google-client-secret` (plus optional `tailscale-auth-key`). User-assigned identity `id-rm-app-prod-eus` fetches secrets via IMDS at service start into `tmpfs` (`/run/resume-matcher/app.env`, mode `0600`) and accesses `strmresumesprod01` (`Standard_GRS`, private `snet-app` VNet firewall) with Entra RBAC tokens (`src/support/resume_storage.rs`).
- **`SEC-4` / `SEC-5` / `SEC-6` RBAC & Account Lifecycle:**
  - Single `Owner`: `kswansi2002_gmail.com#EXT#@kswansi2002gmail.onmicrosoft.com`.
  - Least-privilege groups/principals on `rg-rm-prod-eus`: `rm-operators` (`Virtual Machine Contributor`), `rm-auditors` (`Reader` + `Monitoring Reader`), `rm-cicd-deployer` (`Contributor`).
  - Lifecycle revocation verified (`SEC-6`): temporary principal `rm-temp-contractor-demo` assigned `Reader` on `rg-rm-prod-eus`, verified, then role assignment and SP/App deleted cleanly.
  - **Operator check:** Confirm Entra MFA enforcement (`SEC-4`) for human logins in Microsoft Entra admin center.
- **`SEC-7` Resource Locks:** `CanNotDelete` locks applied on `kv-rm-prod-eus01`, `strmresumesprod01`, and `psql-rm-prod-cus-01`.
- **`SEC-8` Azure Policy:** 5 RG policy assignments active (`pol-allowed-locs-prod`, `pol-req-tag-project-prod`, `pol-req-tag-environment-prod`, `pol-req-tag-owner-prod`, `pol-req-tag-costcenter-prod`).
- **`SEC-9` Security Posture:** Microsoft Defender for Cloud (`Discovery: Standard`, `FoundationalCspm: Standard`) active at subscription scope.

---

## 4. Post-Deploy Status & Remaining Operator Actions

1. **Completed Live Configurations:**
   - **`openai-api-key`** set in `kv-rm-prod-eus01` and verified with live `eval-service` (`HTTP 200`, `gpt-4.1` enrichment & keyword analysis) on both `vm-rm-prod-app-01` and `vm-rm-prod-app-02`.
   - **`google-client-id` & `google-client-secret`** set in `kv-rm-prod-eus01`, migration `2026_12_07_000000_add_google_sub_to_users_table` applied to PostgreSQL, and `/auth/google/redirect` verified live over HTTPS.
   - **Tailscale WireGuard VPN** (`--ssh`, `--advertise-routes=10.0.0.0/16,10.1.0.0/16`, `--accept-dns=false`) connected on both VMs (`vm-rm-prod-app-01`, `vm-rm-prod-app-02`) as an active private management path (`NET-3`, because Azure Bastion Developer SKU does not support peered VNets).
2. **Verify Entra ID MFA (`SEC-4`)** on `kswansi2002@gmail.com` in Entra Security Defaults / Conditional Access.
3. **Configure GitHub Actions OIDC (`AUT-2`/`AUT-3`, optional for automated future pushes):** Add federated credential on `rm-cicd-deployer` (`2b25f56d-c2e5-4807-8a1f-48404b9c8508`) and repository secrets (`AZURE_CLIENT_ID`, `AZURE_TENANT_ID`, `AZURE_SUBSCRIPTION_ID`, `PG_ADMIN_PASSWORD`, `LARAVEL_APP_KEY`, `VM_SSH_PUBLIC_KEY`, `AZURE_DEPLOYER_OBJECT_ID`).
