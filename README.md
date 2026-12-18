# TenancyOS

Property rental and lease management API: Rust, Actix Web, Diesel and PostgreSQL. Phase 1 is the backend only; there is no frontend yet and no real payment, email or SMS integration.

## What it does

Role-based access limited by property assignment (8 roles); properties, buildings, units, rooms and amenities; tenants and verification; leases with activation, renewal, termination, cancellation and expiry; rent schedules, partial and simulated payments, late fees and a security deposit ledger; maintenance requests and work orders; inspections and damage charges; vendors; in-app notifications; reports; audit log.

## Requirements

- Rust stable 1.88 or newer (built and tested with 1.97)
- PostgreSQL 16, with the bundled `btree_gist` extension; the first migration creates it, so the database user must be allowed to (database owner is enough)
- The PostgreSQL client library `libpq` to link against

| OS | Getting libpq |
|---|---|
| Debian/Ubuntu | `sudo apt install libpq-dev` |
| macOS | `brew install libpq` and follow its PATH note |
| Windows | Install PostgreSQL (EDB installer), then in PowerShell: `$env:PQ_LIB_DIR="C:\Program Files\PostgreSQL\16\lib"` and `$env:Path+=";C:\Program Files\PostgreSQL\16\bin"` |

The project has been built and tested on Linux only. The Windows and macOS rows are the usual Diesel setup and have not been tried here.

## Run it

```bash
docker compose up -d db          # or use your own PostgreSQL
cp .env.example .env             # set JWT_SECRET and SEED_DEMO_PASSWORD
cargo run -- seed                # applies migrations, loads demo data into an empty database
cargo run                        # serves http://127.0.0.1:8080
```

Without Docker, create the database first:

```sql
CREATE USER tenancy WITH PASSWORD 'tenancy' CREATEDB;
CREATE DATABASE tenancyos OWNER tenancy;
```

| Command | Effect |
|---|---|
| `cargo run` | Apply pending migrations and serve |
| `cargo run -- migrate` | Migrations only |
| `cargo run -- seed` | Demo data (refused when `APP_ENV=production` or users exist) |
| `cargo run -- openapi` | Print the OpenAPI document |

There is no command that creates the first administrator in an empty production database; see "Known limitations" in `PROJECT_REPORT.md`.

## Demo accounts

All use the password you put in `SEED_DEMO_PASSWORD`, at `@tenancyos.example`:

`admin`, `owner`, `owner2`, `manager`, `finance`, `coordinator`, `technician`, `auditor`, `tenant1`, `tenant2`, `tenant3`

`owner` and `auditor` see Harbor View and Garden Court; `owner2` sees only Central Business Plaza. `tenant3` is in arrears.

## Tests

```bash
export TEST_DATABASE_URL=postgres://tenancy:tenancy@localhost:5432/postgres   # role needs CREATEDB
cargo test
cargo clippy --all-targets -- -D warnings
```

Each integration test creates its own database and drops it afterwards. `TEST_DATABASE_URL` is read from the environment, not from `.env`.

## Layout

```
migrations/        SQL schema, constraints, indexes
src/handlers/      HTTP routes and OpenAPI annotations (thin)
src/services/      business rules and transactions
src/repositories/  scoped, paginated Diesel queries
src/models/        one struct per table
src/dto/           request and response types
src/auth/          passwords, JWT, role matrix, request authentication
src/middleware/    validation extractors, CORS, security headers
tests/             integration tests against real PostgreSQL
docs/              API.md and openapi.json
```

See `docs/API.md` for the API and `HANDOFF.md` for frontend integration.
