# TenancyOS: Phase 1 report

Folder `Full_Stack_projects/93_TenancyOS`, global Project ID **93**, built 2026-12-11. The master tracker was not updated and no ZIP was made; both belong to Phase 2.

**Domain overlap:** `75_PropertyOps` (Django + React) already covers property and rental management. Building TenancyOS anyway was confirmed before work started. It differs in stack, in property-level access for 8 roles, the idempotent payment and deposit ledger, vendors, audit and reporting. No code was copied from it.

## Versions

Rust 1.97.0, PostgreSQL 16.16, Actix Web 4.22.0, Tokio 1.54.1, Diesel 2.4.1, diesel_migrations 2.4.0, Serde 1.0.230, jsonwebtoken 9.3.1, argon2 0.5.3, validator 0.20.0, tracing 0.1.44, tracing-actix-web 0.7.26, utoipa 5.5.0, utoipa-actix-web 0.1.2, rust_decimal 1.43.0, chrono 0.4.46, uuid 1.29.3, actix-cors 0.7.2. `Cargo.lock` pins the full set.

## Summary

All modules A to K are implemented, with the limits listed below. 30 tables; 97 API operations plus `/health`.

## Integrity rules and where they are enforced

| Rule | Enforcement |
|---|---|
| No overlapping leases on a unit | PostgreSQL exclusion constraint, plus unit row lock and a pre-check |
| No overpayment | Invoice row lock, service check, `amount_paid <= amount` constraint |
| No duplicate payment | Required `Idempotency-Key` (unique per user); unique method + reference per property |
| No duplicate rent period or late fee | Partial unique indexes |
| One open work order per request | Partial unique index |
| Deposit never negative or over the agreed sum | Lease row lock and service check |
| Stale edits | `version` column on properties, units, leases and maintenance requests |

## Test results (2026-12-11, Linux)

| Suite | Passed | Failed |
|---|---|---|
| Unit | 10 | 0 |
| Access isolation | 5 | 0 |
| Authentication | 4 | 0 |
| Leases (incl. concurrent activation) | 6 | 0 |
| Finance (incl. concurrent payments) | 6 | 0 |
| Maintenance, inspections, reports, OpenAPI | 4 | 0 |
| **Total** | **35** | **0** |

`cargo clippy --all-targets -- -D warnings` is clean. A live server run against seeded data also passed: health check, sample requests, a sweep of every parameterless GET with nine roles (234 calls, only 200 or 403), and clean shutdown on SIGTERM.

**Not run:** `docker-compose.yml` (no Docker here), any Windows or macOS build, load testing, an independent security review.

**Thinly covered:** most validation rules, unit/building/room/amenity editing, lease documents, vendor update, user administration beyond suspension, and several list filters and sort orders have no dedicated test.

## Known limitations

- No way to create the first administrator outside the demo seed.
- JWTs are not refreshable; the client logs in again after `JWT_TTL_MINUTES`.
- No password reset or email verification. Registration reveals whether an email is taken, and the lockout message reveals that a locked account exists.
- No rate limiting beyond the per-account lockout, which someone else can trigger. Put a limiter in front before exposing it.
- Roles are fixed in code; each user has one role.
- A tenant record is one shared profile: staff of any property it is linked to can edit its contact and verification fields.
- Vendors are shared across portfolios; only their work and cost history is scoped.
- One payment settles one invoice. There is no credit balance, prepayment allocation or payment refund (only reversal, and deposit refunds).
- Termination is refused if payments exist for periods after the end date; reverse them first.
- Late fees are applied only when finance calls the endpoint, once per invoice. They are not scheduled.
- Business dates are UTC, so in Pakistan "today" changes at 05:00 local time.
- The scheduled job and `/jobs/run` act on all properties; they only expire due leases and create reminders.
- Lease documents are metadata only.
- Reports load matching rows and aggregate in memory, which suits demo-sized data.
- The audit log has no database-level protection against edits.
