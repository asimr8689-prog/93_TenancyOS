# TenancyOS: handoff for Phase 2 (React frontend)

Backend is complete for Phase 1: 35 tests pass on Linux. Do not rebuild it. Phase 2 also owns the master tracker row (Project ID 93, Full Stack Development) and the final ZIP.

## Run the backend

See `README.md`. In short: `docker compose up -d db`, `cp .env.example .env` and edit, `cargo run -- seed`, `cargo run`. Tests: set `TEST_DATABASE_URL`, then `cargo test`. First thing to check on the user's Windows machine is that it builds (libpq setup in the README); that has not been tried.

## Contract

- Endpoints, DTOs, schemas and captured examples: `docs/API.md`. Machine-readable: `docs/openapi.json`.
- Generate client types: `npx openapi-typescript ../docs/openapi.json -o src/api/schema.d.ts`

## Environment

| Variable | Meaning |
|---|---|
| `DATABASE_URL` | required |
| `JWT_SECRET` | required, 32+ random characters |
| `JWT_TTL_MINUTES` | default 480 |
| `BIND_ADDR` | default `127.0.0.1:8080` |
| `APP_ENV` | `production` blocks seeding |
| `CORS_ALLOWED_ORIGINS` | comma-separated; default `http://localhost:5173` |
| `DB_POOL_SIZE` | default 10 |
| `JOB_INTERVAL_MINUTES` | default 60, 0 disables |
| `LOG_FORMAT`, `RUST_LOG` | `text`/`json`, tracing filter |
| `SEED_DEMO_PASSWORD`, `TEST_DATABASE_URL` | seed and tests only |

Frontend: `VITE_API_URL=http://127.0.0.1:8080/api/v1`.

## Authentication and authorization

`POST /auth/login` returns `{token, expires_at, user}`. Send `Authorization: Bearer <token>`. There is no refresh token. On any 401, clear the session and show login. `POST /auth/logout` revokes the server session. Role changes, suspension and password change take effect at once.

`GET /auth/me` returns `{user, permissions, tenant_id}`. Drive menus and route guards from `permissions`; `GET /roles` has the whole matrix. The server enforces everything regardless.

| Role | Sees | Property assignment needed |
|---|---|---|
| admin | everything | none |
| owner | own properties, read-only | `owner` |
| manager | assigned properties; leases, tenants, units, maintenance, inspections; finance read-only | `manager` |
| finance | invoices, payments, deposits, late fees for assigned properties | `finance` |
| coordinator | maintenance, inspections, vendors for assigned properties | `maintenance` |
| auditor | read-only plus audit log | `auditor` |
| technician | only work orders assigned to them | none |
| tenant | own leases, invoices, payments, requests, inspections | none (linked tenant record) |

A staff user with no assignment sees empty lists. A tenant account with `tenant_id: null` has not been linked yet; show a "waiting for your property manager" state.

## Data model

```
users 1-* sessions, notifications
users *-* properties          via property_assignments (relationship, dates, ownership %)
properties 1-* buildings, units; *-* amenities
units 1-* rooms; *-* amenities
tenants 0..1-1 users; *-* properties via tenant_properties; 1-* tenant_events
leases *-1 unit, tenant; 0..1 renewed_from lease; 1-* lease_history, lease_documents
leases 1-* invoices 1-* payments; invoices 0..1 late-fee child
leases 1-* deposit_transactions
maintenance_requests *-1 unit; 1-* maintenance_updates, work_orders
work_orders *-1 technician (user) and/or vendor; 0..1 vendor_costs
vendors 1-* vendor_services
inspections *-1 unit, 0..1 lease; 1-* inspection_items, damage_reports
damage_reports 0..1 deposit_transaction
audit_logs *-1 actor, property
```

## State machines (which buttons to show)

- Lease: `draft` → activate → `active` → renew → `renewed` (new lease is `active`) | terminate → `terminated` | job → `expired` (renewable). `cancel` works on drafts and active leases that have not started.
- Invoice: `open` ↔ `partially_paid` ↔ `paid`; `void` only from `open`. "Overdue" is not stored: filter with `status=overdue`, or compare `due_date` with today (UTC).
- Maintenance request: `submitted` → triage → `triaged` → work order → `assigned` → `in_progress` ↔ `on_hold` → `completed` → confirm → `confirmed`, or `satisfied:false` → `triaged`. `cancelled`/`rejected` from submitted or triaged. A cancelled work order returns the request to `triaged`.
- Work order actions: assigned: start, cancel; in_progress: hold, complete (needs `actual_cost`), cancel; on_hold: resume, cancel. Technicians cannot cancel.
- Inspection: fill every checklist item, then complete. Damage: `reported` → charged | waived | resolved.

## React integration instructions

1. Create `frontend/` with Vite + React + TypeScript; keep the backend where it is. Port 5173 is already allowed by CORS.
2. One fetch wrapper: add the bearer token; parse `{error:{code,message,details}}`; map `details` field names onto form fields for 422; handle 401 globally.
3. Money and areas are strings in both directions. Do not do arithmetic with JS floats; use a decimal library or integer cents. Show the property's `currency`.
4. Dates are plain `YYYY-MM-DD`; do not pass them through `new Date()` for display (time-zone shifts).
5. Send `version` from the record you loaded on updates and actions that require it; on 409, refetch and tell the user.
6. Payments: create one `Idempotency-Key` (`crypto.randomUUID()`) per payment form submission and reuse it on retries. 201 means created, 200 means it was already recorded.
7. Tenant "Pay now" uses `POST /payments/simulate` with `outcome` `success` or `decline`. Label it clearly as simulated and never collect card details.
8. Lists: `?page&per_page&sort&order` plus the filters in `docs/API.md`; response is `{data,page,per_page,total}`.
9. Pickers: units `GET /units?property_id=`, tenants `GET /tenants?property_id=`, technicians `GET /technicians`, vendors `GET /vendors?status=active&category=`, amenities `GET /amenities`.
10. Lists return ids, not names (a lease has `unit_id`, `tenant_id`). Fetch and cache the related lists; add a backend field only if that becomes painful. Maintenance detail already includes `location`.
11. Notifications: poll `GET /notifications?status=unread`; there is no push channel.
12. Test against the real backend with the seed accounts, one per role.

## Not implemented

First-admin bootstrap, password reset, token refresh, user self-linking to a tenant record, file upload, scheduled late fees, payment credit balances, editing or deleting buildings, rooms and amenities, deleting any main record. There is no endpoint listing candidate inspectors; omit `inspector_id` to use the current user. Admin assignment screens use `GET /users?role=`. Full list in `PROJECT_REPORT.md`.
