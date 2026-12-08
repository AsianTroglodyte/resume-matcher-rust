# Resume Matcher (Rust + Azure Cloud Deployment)

Full-stack resume evaluation platform built with **Laravel Rust** (`laravel-rust`), **DaisyUI + Tailwind CSS v4**, **PostgreSQL**, **Azure Blob Storage**, and a Python **FastAPI + LiteLLM** evaluation microservice (`eval-service/`).

---

## Application Overview

- **Authentication:** Email/password registration & verification plus optional **Google OAuth** sign-in and account linking (`/auth/google/redirect`, `/auth/google/callback`).
- **Students:** Practice resume evaluation against custom or module job descriptions in personal workspaces; submit resumes to course assignments with async background evaluation (`EvaluateJob`).
- **Instructors & Admins:** Manage modules, student memberships, groups, job listings, and assignments (`all`, selected students, or group-scoped) with claim capacities and due-date overrides.
- **Evaluation Pipeline (`eval-service/`):** Extracts PDF/DOCX/TXT text (`markitdown`), scores keyword overlap, checks resume formatting/AI-phrase warnings, and enriches feedback via LiteLLM (`OPENAI_API_KEY` stored in Azure Key Vault).

---

## Repository Layout

```text
├── src/                    # Rust web application, models, policies, jobs, handlers
│   ├── config/             # Database (PostgreSQL / SQLite) & Azure Storage / EvalService config
│   ├── support/            # Shared helpers including IMDS-authenticated Azure Blob Storage client
│   └── ...
├── database/migrations/    # 17 database migrations (verified on SQLite & PostgreSQL 16)
├── eval-service/           # Python 3.14 FastAPI + LiteLLM evaluation service (port 8001)
├── resources/              # MiniJinja HTML views, Tailwind/DaisyUI CSS, JS
├── tests/                  # Integration & unit tests (79 tests)
├── infra/                  # Modular Azure Bicep IaC (AUT-1, AUT-3, NET-*, SEC-*, OPS-*)
│   ├── main.bicep
│   ├── modules/            # network, security, storage, postgres, compute, monitoring, backup, policy
│   └── params/             # prod.bicepparam & staging.bicepparam
├── deploy/                 # VM provisioning, Key Vault tmpfs secret loader, Nginx TLS/filter, systemd
├── Dockerfile              # Multi-stage Arm64/x64 container build
└── .github/workflows/      # ci.yml (fmt, clippy, test, frontend, bicep) & deploy.yml (staging -> prod)
```

---

## Azure Architecture & Milestone 2 Control Mapping

- **`ARC-1`..`ARC-10` / `NET-1`..`NET-7`:**
  - **App Tier (`eastus`):** `vnet-rm-prod-eus` (`10.0.0.0/16`) with default-deny NSGs on every subnet (`snet-web`, `snet-app`, `snet-db-reserved`). Public Standard Load Balancer `lb-rm-prod-eus` probes `HTTP :80/up` and fronts `2× Standard_B2pts_v2` (Arm64 Ubuntu 24.04 LTS, Zones `1` & `2`).
  - **Nginx Filtering & HTTPS (`NET-6`, `NET-7`):** Nginx listens on `:80` (ACME challenge + `/up` LB probe, `301` redirect to `https://` for user traffic) and `:443` with TLS 1.2/1.3, HSTS, security headers, and rate limiting (`20r/s`, burst `40`).
  - **No Public Management Ports (`NET-3`):** VMs have no public IPs and SSH (`22`) is closed to the Internet; administrative access uses **Tailscale WireGuard VPN** (`--ssh`, subnet routes `10.0.0.0/16` & `10.1.0.0/16`), Azure VM Agent (`az vm run-command`), and Azure Bastion Developer (`bas-rm-prod-eus`, provisioned in Bicep).
  - **Private Data Tier (`centralus`, VNet-peered to `eastus`):** Azure Database for PostgreSQL Flexible Server (`Standard_B1ms`, Postgres 16) inside delegated subnet `10.1.1.0/24` with `publicNetworkAccess: Disabled`, private DNS (`pdz-rm-pg-prod.postgres.database.azure.com`), and `sslmode=require`.
- **`SEC-2`..`SEC-9`:**
  - **Secrets & Managed Identity (`SEC-3`):** User-assigned Managed Identity (`id-rm-app-prod-eus`) reads `app-key`, `db-url`, `openai-api-key`, `google-client-id`, and `google-client-secret` from **Azure Key Vault** (`kv-rm-prod-eus01`) into `tmpfs` (`/run/resume-matcher/app.env`) and accesses **Azure Blob Storage** (`strmresumesprod01`, `Standard_GRS`, `allowSharedKeyAccess: false`, TLS 1.2+) over private VNet Service Endpoints.
  - **Locks & Policy (`SEC-7`, `SEC-8`):** `CanNotDelete` resource locks protect Key Vault, PostgreSQL, and Storage; Azure Policy assignments enforce required tags (`Project`, `Environment`, `Owner`, `CostCenter`) and allowed locations.
- **`AUT-1`..`AUT-7`:**
  - **IaC (`AUT-1`):** `infra/main.bicep` deploys into an empty resource group (see [infra/README.md](infra/README.md)).
  - **CI/CD & Promotion (`AUT-2`, `AUT-3`):** `.github/workflows/ci.yml` checks `cargo fmt`, `clippy`, `cargo test`, `tsc`, `vp check`, Vite build, and `az bicep build`. `.github/workflows/deploy.yml` builds an Arm64 release, deploys `staging`, and performs a rolling update (`vm-rm-prod-app-01` → `vm-rm-prod-app-02`, `AUT-4`) with automated `/up` health verification and rollback (`deploy/rollback-vm.sh`, `AUT-6`).
  - **Patching & Versioning (`AUT-5`, `AUT-7`):** Automated weekly Linux patching (`mc-rm-os-patch-prod`) and `APP_VERSION` surfaced in `/api/version` and the dashboard footer.

Full requirement verification evidence and post-deploy commands are documented in [docs/MILESTONE_2_EVIDENCE.md](docs/MILESTONE_2_EVIDENCE.md).

---

## Local Development

```bash
cp .env.example .env
cargo run -- key:generate --show   # paste into APP_KEY in .env
cargo run -- migrate --force
npm ci && npm run build
cargo test
cargo clippy --all-targets -- -D warnings
```
