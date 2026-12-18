# TenancyOS API reference

Generated from `docs/openapi.json` (also served at `/api/v1/openapi.json`). Base path `/api/v1`; `GET /health` sits outside it.

## Conventions

- `Authorization: Bearer <token>` on every endpoint not marked public.
- Roles listed below are also limited to records in their scope (assigned properties, own tenant record, or assigned work orders). Out-of-scope ids answer 404.
- Money and areas are decimal **strings** (`"1000.00"`). Dates are `YYYY-MM-DD` (UTC calendar); timestamps are RFC 3339.
- Lists return `{data, page, per_page, total}`; `per_page` is 1-100 (default 20); `order` is `asc` or `desc`. Filters not named for an endpoint are ignored.
- Request bodies reject unknown fields and are limited to 64 KiB.
- Errors: `{"error": {"code", "message", "details"?}}`. 400 bad_request, 401 unauthorized, 403 forbidden, 404 not_found, 409 conflict (duplicate, stale `version`, invalid state), 422 validation_failed / unprocessable, 500 internal_error.

## Endpoints

### Units

| Method and path | Body | Success | Who | Notes |
|---|---|---|---|---|
| `GET /amenities` |  | 200 Amenity[] | admin, owner, manager, finance, coordinator, auditor |  |
| `POST /amenities` | CreateAmenity | 201 Amenity | admin, manager |  |
| `GET /units` |  | 200 Page of Unit | admin, owner, manager, finance, coordinator, auditor | Filters: property_id, status, q. Sort: unit_number, market_rent, created_at. |
| `GET /units/{id}` |  | 200 UnitDetail | admin, owner, manager, finance, coordinator, auditor |  |
| `PUT /units/{id}` | UpdateUnit | 200 Unit | admin, manager |  |
| `PUT /units/{id}/amenities` | SetAmenities | 200 Amenity[] | admin, manager |  |
| `POST /units/{id}/rooms` | CreateRoom | 201 Room | admin, manager |  |

### Audit

| Method and path | Body | Success | Who | Notes |
|---|---|---|---|---|
| `GET /audit-logs` |  | 200 Page of AuditLog | admin, auditor | Admin sees all; auditors their properties. Filters: property_id, entity_type, from, to. |

### Auth

| Method and path | Body | Success | Who | Notes |
|---|---|---|---|---|
| `POST /auth/change-password` | ChangePassword | 200 Message | any signed-in user | Also revokes all other sessions. |
| `POST /auth/login` | Login | 200 AuthResponse | public | Returns a bearer token. Five failures lock the account for 15 minutes. |
| `POST /auth/logout` |  | 200 Message | any signed-in user | Revokes the current session. |
| `GET /auth/me` |  | 200 Me | any signed-in user |  |
| `PUT /auth/me` | UpdateProfile | 200 User | any signed-in user |  |
| `POST /auth/register` | Register | 201 AuthResponse | public | Public sign-up; always creates a tenant-role account. |

### Finance

| Method and path | Body | Success | Who | Notes |
|---|---|---|---|---|
| `POST /billing/late-fees` |  | 200 LateFeeResult | admin, finance |  |
| `GET /invoices` |  | 200 Page of Invoice | admin, owner, manager, finance, tenant, auditor | Rent schedule and charges. Filters: property_id, lease_id, tenant_id, status (or overdue), from/to (due date), q. Sort: due_date, amount, created_at. |
| `POST /invoices` | CreateCharge | 201 Invoice | admin, finance |  |
| `GET /invoices/{id}` |  | 200 Invoice | admin, owner, manager, finance, tenant, auditor |  |
| `POST /invoices/{id}/void` | Reason | 200 Invoice | admin, finance |  |
| `GET /leases/{id}/balance` |  | 200 Balance[] | admin, owner, manager, finance, tenant, auditor |  |
| `GET /leases/{id}/deposit` |  | 200 DepositLedger | admin, owner, manager, finance, tenant, auditor |  |
| `POST /leases/{id}/deposit` | CreateDepositTransaction | 201 DepositTransaction | admin, finance |  |
| `GET /payments` |  | 200 Page of Payment | admin, owner, manager, finance, tenant, auditor | Filters: property_id, lease_id, tenant_id, status, from/to, q. Sort: paid_on, amount, created_at. |
| `POST /payments` | RecordPayment | 201 Payment | admin, finance | 201 when recorded, 200 when the same Idempotency-Key is replayed. Requires `Idempotency-Key`. |
| `POST /payments/simulate` | SimulatePayment | 201 Payment | tenant | Tenant self-service stand-in for a gateway. No money moves. Requires `Idempotency-Key`. |
| `POST /payments/{id}/reverse` | Reason | 200 Payment | admin, finance |  |
| `GET /refunds` |  | 200 Page of DepositTransaction | admin, owner, manager, finance, auditor | Deposit refunds. Filters: property_id, lease_id. |

### Inspections

| Method and path | Body | Success | Who | Notes |
|---|---|---|---|---|
| `POST /damages/{id}/charge` | ChargeDamage | 200 DamageReport | admin, finance | Deducts from the lease deposit. |
| `POST /damages/{id}/resolve` | ResolveDamage | 200 DamageReport | admin, manager, coordinator |  |
| `GET /inspections` |  | 200 Page of Inspection | admin, owner, manager, coordinator, tenant, auditor | Filters: property_id, unit_id, status, from/to. |
| `POST /inspections` | CreateInspection | 201 InspectionDetail | admin, manager, coordinator | Pre-fills the default checklist. |
| `GET /inspections/{id}` |  | 200 InspectionDetail | admin, owner, manager, coordinator, tenant, auditor |  |
| `POST /inspections/{id}/cancel` |  | 200 Inspection | admin, manager, coordinator |  |
| `POST /inspections/{id}/complete` | CompleteInspection | 200 Inspection | admin, manager, coordinator |  |
| `POST /inspections/{id}/damages` | CreateDamage | 201 DamageReport | admin, manager, coordinator |  |
| `PUT /inspections/{id}/items` | RecordItems | 200 InspectionDetail | admin, manager, coordinator |  |

### Notifications

| Method and path | Body | Success | Who | Notes |
|---|---|---|---|---|
| `POST /jobs/run` |  | 200 JobResult | admin, manager | Expires leases and creates due reminders. Idempotent. |
| `GET /notifications` |  | 200 Page of Notification | own notifications | The caller's own history. Filter: status=unread|read. |
| `POST /notifications/read-all` |  | 200 Message | own notifications |  |
| `POST /notifications/{id}/read` |  | 200 Message | own notifications |  |

### Leases

| Method and path | Body | Success | Who | Notes |
|---|---|---|---|---|
| `GET /leases` |  | 200 Page of Lease | admin, owner, manager, finance, tenant, auditor | Filters: property_id, unit_id, tenant_id, status, from/to (end date), q. Sort: start_date, end_date, rent_amount, created_at. |
| `POST /leases` | LeaseInput | 201 Lease | admin, manager | Creates a draft. |
| `GET /leases/{id}` |  | 200 Lease | admin, owner, manager, finance, tenant, auditor |  |
| `PUT /leases/{id}` | LeaseInput | 200 Lease | admin, manager | Drafts only. |
| `POST /leases/{id}/activate` | VersionOnly | 200 Lease | admin, manager | Issues the rent schedule. |
| `POST /leases/{id}/cancel` | VersionOnly | 200 Lease | admin, manager |  |
| `GET /leases/{id}/documents` |  | 200 LeaseDocument[] | admin, owner, manager, finance, tenant, auditor |  |
| `POST /leases/{id}/documents` | CreateDocument | 201 LeaseDocument | admin, manager | Metadata only; no file upload. |
| `GET /leases/{id}/history` |  | 200 LeaseEvent[] | admin, owner, manager, finance, tenant, auditor |  |
| `POST /leases/{id}/renew` | RenewLease | 201 Lease | admin, manager | Creates and activates the follow-on lease. |
| `POST /leases/{id}/terminate` | TerminateLease | 200 Lease | admin, manager |  |

### Maintenance

| Method and path | Body | Success | Who | Notes |
|---|---|---|---|---|
| `GET /maintenance` |  | 200 Page of MaintenanceRequest | admin, owner, manager, coordinator, technician, tenant, auditor | Filters: property_id, unit_id, status, priority, category, q. Sort: created_at, priority, status. |
| `POST /maintenance` | CreateMaintenance | 201 MaintenanceRequest | admin, manager, coordinator, tenant |  |
| `GET /maintenance/{id}` |  | 200 WorkOrderList | admin, owner, manager, coordinator, technician, tenant, auditor | Request with progress history; work orders are hidden from tenants. |
| `POST /maintenance/{id}/close` | CloseRequest | 200 MaintenanceRequest | admin, manager, coordinator; tenant (cancel own, before assignment) |  |
| `POST /maintenance/{id}/confirm` | ConfirmCompletion | 200 MaintenanceRequest | admin, manager, coordinator; tenant (own) |  |
| `POST /maintenance/{id}/triage` | Triage | 200 MaintenanceRequest | admin, manager, coordinator |  |
| `POST /maintenance/{id}/work-orders` | CreateWorkOrder | 201 WorkOrder | admin, manager, coordinator |  |
| `GET /technicians` |  | 200 Technician[] | admin, manager, coordinator | Active technicians for assignment. |
| `GET /work-orders` |  | 200 Page of WorkOrder | admin, owner, manager, coordinator, technician, tenant, auditor | Technicians see only their own. Filters: property_id, status. |
| `POST /work-orders/{id}/status` | WorkOrderStatus | 200 WorkOrder | admin, manager, coordinator, technician | start, hold, resume, complete, cancel. |

### Properties

| Method and path | Body | Success | Who | Notes |
|---|---|---|---|---|
| `GET /properties` |  | 200 Page of Property | admin, owner, manager, finance, coordinator, auditor | Filters: q, status. Sort: name, code, city, created_at. |
| `POST /properties` | PropertyInput | 201 Property | admin | Administrator only. |
| `GET /properties/{id}` |  | 200 PropertyDetail | admin, owner, manager, finance, coordinator, auditor |  |
| `PUT /properties/{id}` | UpdateProperty | 200 Property | admin, manager |  |
| `PUT /properties/{id}/amenities` | SetAmenities | 200 Amenity[] | admin, manager |  |
| `GET /properties/{id}/assignments` |  | 200 Assignment[] | admin, owner, manager, finance, coordinator, auditor | Ownership and management records. |
| `POST /properties/{id}/assignments` | CreateAssignment | 201 Assignment | admin | Administrator only; grants property access. |
| `DELETE /properties/{id}/assignments/{child}` |  | 200 Assignment | admin | Ends the assignment and its access immediately. |
| `POST /properties/{id}/buildings` | CreateBuilding | 201 Building | admin, manager |  |
| `POST /properties/{id}/units` | UnitInput | 201 Unit | admin, manager |  |

### Reports

| Method and path | Body | Success | Who | Notes |
|---|---|---|---|---|
| `GET /reports/financial` |  | 200 FinancialSummary[] | admin, owner, manager, finance, tenant, auditor | Filters: property_id, from, to. |
| `GET /reports/lease-expirations` |  | 200 ExpiringLease[] | admin, owner, manager, finance, tenant, auditor | Filters: property_id, to (default 90 days). |
| `GET /reports/maintenance-costs` |  | 200 MaintenanceCostRow[] | admin, owner, manager, coordinator, technician, tenant, auditor | Filters: property_id, from, to. |
| `GET /reports/occupancy` |  | 200 OccupancyReport | admin, owner, manager, finance, coordinator, auditor | Filters: property_id, to (as-of date). |
| `GET /reports/outstanding` |  | 200 OutstandingRow[] | admin, owner, manager, finance, tenant, auditor | Filter: property_id. |
| `GET /reports/property-performance` |  | 200 PerformanceRow[] | admin, owner, manager, finance, tenant, auditor | Filters: property_id, from, to. |
| `GET /reports/rental-income` |  | 200 IncomeRow[] | admin, owner, manager, finance, tenant, auditor | Monthly collections. Filters: property_id, from, to. |
| `GET /reports/tenancy` |  | 200 TenancyStats | admin, owner, manager, finance, auditor | Filter: property_id. |

### Users

| Method and path | Body | Success | Who | Notes |
|---|---|---|---|---|
| `GET /roles` |  | 200 RoleInfo[] | any signed-in user | The fixed role/permission matrix. |
| `GET /users` |  | 200 Page of User | admin | Filters: q, status, role. Sort: email, full_name, created_at. |
| `POST /users` | CreateUser | 201 User | admin |  |
| `GET /users/{id}` |  | 200 User | admin |  |
| `PATCH /users/{id}` | UpdateUser | 200 User | admin | Change role or account status; revokes the user's sessions. |

### Tenants

| Method and path | Body | Success | Who | Notes |
|---|---|---|---|---|
| `GET /tenants` |  | 200 Page of Tenant | admin, owner, manager, finance, auditor | Filters: q, status (verification), property_id. Sort: full_name, created_at. |
| `POST /tenants` | CreateTenant | 201 Tenant | admin, manager |  |
| `GET /tenants/{id}` |  | 200 TenantDetail | admin, owner, manager, finance, auditor; tenant (own record) |  |
| `PUT /tenants/{id}` | UpdateTenant | 200 Tenant | admin, manager; tenant (own record) | Staff, or the tenant editing their own contact details. |
| `POST /tenants/{id}/account` | LinkAccount | 200 Tenant | admin, manager | Links a registered tenant-role user to this record. |
| `GET /tenants/{id}/balance` |  | 200 Balance[] | admin, owner, manager, finance, tenant, auditor |  |
| `GET /tenants/{id}/history` |  | 200 TenantEvent[] | admin, owner, manager, finance, auditor |  |
| `POST /tenants/{id}/verification` | VerifyTenant | 200 Tenant | admin, manager |  |

### Vendors

| Method and path | Body | Success | Who | Notes |
|---|---|---|---|---|
| `GET /vendors` |  | 200 Page of Vendor | admin, manager, coordinator, auditor | Filters: q, status, category. |
| `POST /vendors` | VendorInput | 201 VendorDetail | admin, manager, coordinator |  |
| `GET /vendors/{id}` |  | 200 VendorDetail | admin, manager, coordinator, auditor |  |
| `PUT /vendors/{id}` | VendorInput | 200 VendorDetail | admin, manager, coordinator |  |
| `GET /vendors/{id}/history` |  | 200 VendorHistory | admin, manager, coordinator, auditor |  |

## Schemas

`field?` marks an optional field.

**ActiveStatus**: `Active`, `Inactive`

**Amenity**: `id` string (uuid), `name` string

**Assignment**: `end_date?` string (date) | null, `id` string (uuid), `ownership_percent?` string | null, `property_id` string (uuid), `relationship` string, `start_date` string (date), `user_id` string (uuid)

**AuditLog**: `action` string, `actor_id?` string (uuid) | null, `created_at` string (date-time), `detail` , `entity_id?` string (uuid) | null, `entity_type` string, `id` string (uuid), `property_id?` string (uuid) | null

**AuthResponse**: `expires_at` string (date-time), `token` string, `user` User

**Balance**: `as_of` string (date), `currency` string, `due_now` string, `overdue` string, `total_paid` string, `upcoming` string

**Building**: `floors` integer (int32), `id` string (uuid), `name` string, `property_id` string (uuid)

**Category**: `Plumbing`, `Electrical`, `Hvac`, `Appliance`, `Structural`, `Pest`, `Cleaning`, `Security`, `Other`

**ChangePassword**: `current_password` string, `new_password` string

**ChargeDamage**: `amount` string

**ChargeKind**: `Damage`, `Other`

**ChecklistEntry**: `area` string, `condition` Condition, `item` string, `notes?` string | null

**CloseAction**: `Cancel`, `Reject`

**CloseRequest**: `action` CloseAction, `reason` string

**CompleteInspection**: `notes?` string | null, `overall_condition` Condition

**Condition**: `Excellent`, `Good`, `Fair`, `Poor`, `Damaged`, `Missing`

**ConfirmCompletion**: `note?` string | null, `satisfied` boolean

**Count**: `count` integer (int64), `key` string

**CreateAmenity**: `name` string

**CreateAssignment**: `ownership_percent?` string | null, `relationship` Relationship, `start_date?` string (date) | null, `user_id` string (uuid)

**CreateBuilding**: `floors` integer (int32), `name` string

**CreateCharge**: `amount` string, `description` string, `due_date` string (date), `kind` ChargeKind, `lease_id` string (uuid)

**CreateDamage**: `description` string, `estimated_cost` string, `severity` Severity

**CreateDepositTransaction**: `amount` string, `kind` DepositKind, `reason` string, `reference?` string | null

**CreateDocument**: `content_type` string, `document_type` string, `filename` string, `size_bytes` integer (int64), `storage_reference` string

**CreateInspection**: `inspection_type` InspectionType, `inspector_id?` string (uuid) | null, `lease_id?` string (uuid) | null, `scheduled_date` string (date), `unit_id` string (uuid)

**CreateMaintenance**: `category` Category, `description` string, `priority` Priority, `title` string, `unit_id` string (uuid)

**CreateRoom**: `area_sqm?` string | null, `name` string, `room_type` string

**CreateTenant**: `email` string, `emergency_name?` string | null, `emergency_phone?` string | null, `emergency_relation?` string | null, `full_name` string, `phone` string, `property_id` string (uuid)

**CreateUser**: `email` string, `full_name` string, `password` string, `phone?` string | null, `role` Role

**CreateWorkOrder**: `estimated_cost?` string | null, `instructions?` string | null, `scheduled_for?` string (date) | null, `technician_id?` string (uuid) | null, `vendor_id?` string (uuid) | null

**DamageReport**: `created_at` string (date-time), `description` string, `estimated_cost` string, `id` string (uuid), `inspection_id` string (uuid), `property_id` string (uuid), `severity` string, `status` string

**DamageResolution**: `Waived`, `Resolved`

**DepositKind**: `Received`, `Deduction`, `Refund`

**DepositLedger**: `agreed` string, `held` string, `transactions` DepositTransaction[]

**DepositTransaction**: `amount` string, `created_at` string (date-time), `damage_report_id?` string (uuid) | null, `id` string (uuid), `kind` string, `lease_id` string (uuid), `property_id` string (uuid), `reason` string, `recorded_by` string (uuid), `reference?` string | null

**ErrorBody**: `code` string, `details?` , `message` string

**ErrorResponse**: `error` ErrorBody

**ExpiringLease**: `days_remaining` integer (int64), `lease` Lease

**FinancialSummary**: `collected` string, `currency` string, `deposits_held` string, `deposits_refunded` string, `invoiced` string, `late_fees_invoiced` string, `outstanding` string, `overdue` string

**Frequency**: `Monthly`, `Quarterly`, `Semiannual`, `Annual`

**IncomeRow**: `collected` string, `currency` string, `month` string

**Inspection**: `completed_at?` string (date-time) | null, `created_at` string (date-time), `id` string (uuid), `inspection_type` string, `inspector_id?` string (uuid) | null, `lease_id?` string (uuid) | null, `notes?` string | null, `overall_condition?` string | null, `property_id` string (uuid), `scheduled_date` string (date), `status` string, `unit_id` string (uuid)

**InspectionDetail**: `completed_at?` string (date-time) | null, `created_at` string (date-time), `id` string (uuid), `inspection_type` string, `inspector_id?` string (uuid) | null, `lease_id?` string (uuid) | null, `notes?` string | null, `overall_condition?` string | null, `property_id` string (uuid), `scheduled_date` string (date), `status` string, `unit_id` string (uuid), `damages` DamageReport[], `items` InspectionItem[]

**InspectionItem**: `area` string, `condition?` string | null, `id` string (uuid), `inspection_id` string (uuid), `item` string, `notes?` string | null

**InspectionType**: `MoveIn`, `MoveOut`, `Routine`

**Invoice**: `amount` string, `amount_paid` string, `created_at` string (date-time), `description` string, `due_date` string (date), `id` string (uuid), `invoice_number` string, `kind` string, `lease_id` string (uuid), `parent_invoice_id?` string (uuid) | null, `period_end?` string (date) | null, `period_start?` string (date) | null, `property_id` string (uuid), `status` string, `tenant_id` string (uuid)

**JobResult**: `leases_expired` integer, `notifications_created` integer

**LateFeeResult**: `created` Invoice[]

**LateFeeType**: `None`, `Flat`, `Percent`

**Lease**: `created_at` string (date-time), `created_by` string (uuid), `end_date` string (date), `grace_days` integer (int32), `id` string (uuid), `late_fee_type` string, `late_fee_value` string, `lease_number` string, `payment_frequency` string, `property_id` string (uuid), `renewed_from?` string (uuid) | null, `rent_amount` string, `security_deposit` string, `start_date` string (date), `status` string, `tenant_id` string (uuid), `terminated_on?` string (date) | null, `termination_reason?` string | null, `unit_id` string (uuid), `version` integer (int32)

**LeaseDocument**: `content_type` string, `created_at` string (date-time), `document_type` string, `filename` string, `id` string (uuid), `lease_id` string (uuid), `size_bytes` integer (int64), `storage_reference` string, `uploaded_by` string (uuid)

**LeaseEvent**: `action` string, `actor_id?` string (uuid) | null, `created_at` string (date-time), `detail?` string | null, `from_status?` string | null, `id` string (uuid), `lease_id` string (uuid), `to_status` string

**LeaseInput**: `end_date` string (date), `grace_days` integer (int32), `late_fee_type` LateFeeType, `late_fee_value` string, `payment_frequency` Frequency, `rent_amount` string, `security_deposit` string, `start_date` string (date), `tenant_id` string (uuid), `unit_id` string (uuid)

**LinkAccount**: `email` string

**Location**: `address_line` string, `city` string, `property_name` string, `unit_number` string

**Login**: `email` string, `password` string

**MaintenanceCostRow**: `actual` string, `category` string, `currency` string, `estimated` string, `property_id` string (uuid), `work_orders` integer (int64)

**MaintenanceRequest**: `category` string, `confirmation_note?` string | null, `confirmed_at?` string (date-time) | null, `created_at` string (date-time), `description` string, `id` string (uuid), `priority` string, `property_id` string (uuid), `requested_by` string (uuid), `status` string, `tenant_id?` string (uuid) | null, `ticket_number` string, `title` string, `unit_id` string (uuid), `version` integer (int32)

**MaintenanceUpdate**: `actor_id` string (uuid), `created_at` string (date-time), `from_status?` string | null, `id` string (uuid), `note?` string | null, `request_id` string (uuid), `to_status` string

**ManualUnitStatus**: `Available`, `Maintenance`, `Inactive`

**Me**: `permissions` Permission[], `tenant_id?` string (uuid) | null, `user` User

**Message**: `message` string

**Money**: `amount` string, `currency` string

**Notification**: `body` string, `created_at` string (date-time), `dedupe_key` string, `entity_id?` string (uuid) | null, `entity_type?` string | null, `id` string (uuid), `kind` string, `read_at?` string (date-time) | null, `title` string, `user_id` string (uuid)

**OccupancyReport**: `as_of` string (date), `properties` OccupancyRow[], `totals` OccupancyRow

**OccupancyRow**: `available` integer (int64), `maintenance` integer (int64), `occupancy_rate` string, `occupied` integer (int64), `property_id` string (uuid), `property_name` string, `reserved` integer (int64), `total_units` integer (int64)

**OutstandingRow**: `currency` string, `lease_id` string (uuid), `oldest_due_date` string (date), `outstanding` string, `overdue` string, `tenant_id` string (uuid), `tenant_name` string

**Payment**: `amount` string, `created_at` string (date-time), `id` string (uuid), `idempotency_key` string, `invoice_id` string (uuid), `lease_id` string (uuid), `method` string, `paid_on` string (date), `property_id` string (uuid), `receipt_number` string, `recorded_by` string (uuid), `reference?` string | null, `reversal_reason?` string | null, `reversed_at?` string (date-time) | null, `status` string, `tenant_id` string (uuid)

**PaymentMethod**: `Cash`, `BankTransfer`, `Cheque`, `CardSimulated`, `OnlineSimulated`

**PerformanceRow**: `collected` string, `currency` string, `maintenance_cost` string, `net` string, `occupancy_rate` string, `outstanding` string, `property_id` string (uuid), `property_name` string

**Permission**: `manage_users`, `create_properties`, `manage_properties`, `view_properties`, `manage_tenants`, `view_tenants`, `manage_leases`, `view_leases`, `view_finance`, `manage_finance`, `pay_own_invoices`, `create_maintenance`, `view_maintenance`, `manage_maintenance`, `progress_work_orders`, `view_inspections`, `manage_inspections`, `view_vendors`, `manage_vendors`, `view_reports`, `view_audit`, `run_jobs`

**Priority**: `Low`, `Medium`, `High`, `Emergency`

**Property**: `address_line` string, `city` string, `code` string, `country` string, `created_at` string (date-time), `currency` string, `description?` string | null, `id` string (uuid), `name` string, `postal_code?` string | null, `property_type` string, `region?` string | null, `status` string, `version` integer (int32)

**PropertyDetail**: `address_line` string, `city` string, `code` string, `country` string, `created_at` string (date-time), `currency` string, `description?` string | null, `id` string (uuid), `name` string, `postal_code?` string | null, `property_type` string, `region?` string | null, `status` string, `version` integer (int32), `amenities` Amenity[], `buildings` Building[], `unit_count` integer (int64)

**PropertyInput**: `address_line` string, `city` string, `code` string, `country` string, `currency` string, `description?` string | null, `name` string, `postal_code?` string | null, `property_type` PropertyType, `region?` string | null

**PropertyStatus**: `Active`, `UnderRenovation`, `Inactive`

**PropertyType**: `Residential`, `Commercial`, `MixedUse`, `Industrial`

**Reason**: `reason` string

**RecordItems**: `items` ChecklistEntry[]

**RecordPayment**: `amount` string, `invoice_id` string (uuid), `method` PaymentMethod, `paid_on?` string (date) | null, `reference?` string | null

**Register**: `email` string, `full_name` string, `password` string, `phone?` string | null

**Relationship**: `Owner`, `Manager`, `Finance`, `Maintenance`, `Auditor`

**RenewLease**: `end_date` string (date), `rent_amount?` string | null, `security_deposit?` string | null, `version` integer (int32)

**ResolveDamage**: `status` DamageResolution

**Role**: `admin`, `owner`, `manager`, `finance`, `coordinator`, `technician`, `tenant`, `auditor`

**RoleInfo**: `permissions` Permission[], `role` Role

**Room**: `area_sqm?` string | null, `id` string (uuid), `name` string, `room_type` string, `unit_id` string (uuid)

**SetAmenities**: `amenity_ids` string (uuid)[]

**Severity**: `Minor`, `Moderate`, `Major`

**SimulatePayment**: `amount` string, `invoice_id` string (uuid), `outcome` SimulatedOutcome

**SimulatedOutcome**: `Success`, `Decline`

**Technician**: `full_name` string, `id` string (uuid), `phone?` string | null

**TenancyStats**: `active_leases` integer (int64), `average_term_days` integer (int64), `leases_by_status` Count[], `tenants_by_verification` Count[], `tenants_total` integer (int64)

**Tenant**: `created_at` string (date-time), `email` string, `emergency_name?` string | null, `emergency_phone?` string | null, `emergency_relation?` string | null, `full_name` string, `id` string (uuid), `phone` string, `user_id?` string (uuid) | null, `verification_note?` string | null, `verification_status` string

**TenantDetail**: `created_at` string (date-time), `email` string, `emergency_name?` string | null, `emergency_phone?` string | null, `emergency_relation?` string | null, `full_name` string, `id` string (uuid), `phone` string, `user_id?` string (uuid) | null, `verification_note?` string | null, `verification_status` string, `properties` TenantProperty[]

**TenantEvent**: `actor_id?` string (uuid) | null, `created_at` string (date-time), `detail` string, `event_type` string, `id` string (uuid), `property_id?` string (uuid) | null, `tenant_id` string (uuid)

**TenantProperty**: `property_id` string (uuid), `relationship` string, `since` string (date), `tenant_id` string (uuid)

**TerminateLease**: `reason` string, `terminated_on` string (date), `version` integer (int32)

**Triage**: `category` Category, `priority` Priority, `version` integer (int32)

**Unit**: `area_sqm?` string | null, `bathrooms` integer (int32), `bedrooms` integer (int32), `building_id?` string (uuid) | null, `created_at` string (date-time), `id` string (uuid), `market_rent` string, `property_id` string (uuid), `status` string, `unit_number` string, `unit_type` string, `version` integer (int32)

**UnitDetail**: `area_sqm?` string | null, `bathrooms` integer (int32), `bedrooms` integer (int32), `building_id?` string (uuid) | null, `created_at` string (date-time), `id` string (uuid), `market_rent` string, `property_id` string (uuid), `status` string, `unit_number` string, `unit_type` string, `version` integer (int32), `amenities` Amenity[], `rooms` Room[]

**UnitInput**: `area_sqm?` string | null, `bathrooms` integer (int32), `bedrooms` integer (int32), `building_id?` string (uuid) | null, `market_rent` string, `unit_number` string, `unit_type` UnitType

**UnitType**: `Apartment`, `House`, `Studio`, `Office`, `Retail`, `Warehouse`, `Parking`, `Room`

**UpdateProfile**: `full_name` string, `phone?` string | null

**UpdateProperty**: `description?` string | null, `name` string, `status` PropertyStatus, `version` integer (int32)

**UpdateTenant**: `email` string, `emergency_name?` string | null, `emergency_phone?` string | null, `emergency_relation?` string | null, `full_name` string, `phone` string

**UpdateUnit**: `market_rent` string, `status?` null + ManualUnitStatus, `version` integer (int32)

**UpdateUser**: `role?` null + Role, `status?` null + UserStatus

**User**: `created_at` string (date-time), `email` string, `full_name` string, `id` string (uuid), `phone?` string | null, `role` string, `status` string, `updated_at` string (date-time)

**UserStatus**: `Active`, `Suspended`, `Deactivated`

**Vendor**: `contact_name?` string | null, `created_at` string (date-time), `email?` string | null, `id` string (uuid), `name` string, `phone` string, `status` string

**VendorCost**: `amount` string, `description` string, `id` string (uuid), `incurred_on` string (date), `property_id` string (uuid), `vendor_id` string (uuid), `work_order_id?` string (uuid) | null

**VendorDetail**: `contact_name?` string | null, `created_at` string (date-time), `email?` string | null, `id` string (uuid), `name` string, `phone` string, `status` string, `services` string[]

**VendorHistory**: `costs` VendorCost[], `total_cost_by_currency` Money[], `work_orders` WorkOrder[]

**VendorInput**: `contact_name?` string | null, `email?` string | null, `name` string, `phone` string, `services` Category[], `status?` null + ActiveStatus

**Verification**: `Unverified`, `Pending`, `Verified`, `Rejected`

**VerifyTenant**: `note?` string | null, `status` Verification

**VersionOnly**: `version` integer (int32)

**WorkAction**: `Start`, `Hold`, `Resume`, `Complete`, `Cancel`

**WorkOrder**: `actual_cost?` string | null, `completed_at?` string (date-time) | null, `created_at` string (date-time), `estimated_cost?` string | null, `id` string (uuid), `instructions?` string | null, `order_number` string, `property_id` string (uuid), `request_id` string (uuid), `scheduled_for?` string (date) | null, `started_at?` string (date-time) | null, `status` string, `technician_id?` string (uuid) | null, `vendor_id?` string (uuid) | null

**WorkOrderList**: `location` Location, `request` MaintenanceRequest, `updates` MaintenanceUpdate[], `work_orders` WorkOrder[]

**WorkOrderStatus**: `action` WorkAction, `actual_cost?` string | null, `note?` string | null

## Captured examples

Recorded from a running server loaded with the demo seed. Ids differ on every install; the token is shortened.

### Log in

```http
POST /api/v1/auth/login

{
  "email": "manager@tenancyos.example",
  "password": "DemoPass123!"
}
```

Response `200`:

```json
{
  "token": "eyJ0eXAiOiJKV1QiLCJh...",
  "expires_at": "2026-12-11T13:28:23.565512734Z",
  "user": {
    "id": "f34be7ed-3a2d-40d0-90a7-f0cb833c998e",
    "email": "manager@tenancyos.example",
    "full_name": "Maria Manager",
    "phone": null,
    "role": "manager",
    "status": "active",
    "created_at": "2026-12-11T05:28:18.669497Z",
    "updated_at": "2026-12-11T05:28:18.669497Z"
  }
}
```

### Current user (tenant)

```http
GET /api/v1/auth/me
```

Response `200`:

```json
{
  "user": {
    "id": "d5e3372e-0a2a-4a2a-8837-2b042573dc1c",
    "email": "tenant1@tenancyos.example",
    "full_name": "Ayesha Tenant",
    "phone": null,
    "role": "tenant",
    "status": "active",
    "created_at": "2026-12-11T05:28:20.454228Z",
    "updated_at": "2026-12-11T05:28:20.454228Z"
  },
  "permissions": [
    "view_leases",
    "view_finance",
    "pay_own_invoices",
    "create_maintenance",
    "view_maintenance",
    "view_inspections"
  ],
  "tenant_id": "5673f4d2-5960-4017-adb9-13dc7b06c04c"
}
```

### Paginated list

```http
GET /api/v1/properties?per_page=1&sort=code
```

Response `200`:

```json
{
  "data": [
    {
      "id": "26aa1349-484d-4853-9765-d230a89b6e35",
      "code": "CBP",
      "name": "Central Business Plaza",
      "property_type": "commercial",
      "address_line": "3 Demo Street",
      "city": "Islamabad",
      "region": null,
      "postal_code": null,
      "country": "Pakistan",
      "description": "Fictional demo property",
      "currency": "PKR",
      "status": "active",
      "version": 1,
      "created_at": "2026-12-11T05:28:21.545595Z"
    }
  ],
  "page": 1,
  "per_page": 1,
  "total": 3
}
```

### Leases

```http
GET /api/v1/leases?status=active&per_page=1
```

Response `200`:

```json
{
  "data": [
    {
      "id": "8e3654e7-b018-496d-a3e0-bfa9c0de49b0",
      "lease_number": "LS-227311BA98AA",
      "property_id": "08e5b9b9-1eb3-4995-a3aa-70650363f5e6",
      "unit_id": "15457e68-9c67-4c7e-a8f3-14817c9ceec5",
      "tenant_id": "d9735667-35d7-4d2c-8524-658e49694826",
      "start_date": "2026-10-11",
      "end_date": "2027-10-10",
      "rent_amount": "47500.00",
      "payment_frequency": "monthly",
      "security_deposit": "95000.00",
      "late_fee_type": "percent",
      "late_fee_value": "5.00",
      "grace_days": 5,
      "status": "active",
      "renewed_from": null,
      "terminated_on": null,
      "termination_reason": null,
      "version": 2,
      "created_by": "f34be7ed-3a2d-40d0-90a7-f0cb833c998e",
      "created_at": "2026-12-11T05:28:21.650356Z"
    }
  ],
  "page": 1,
  "per_page": 1,
  "total": 3
}
```

### Overdue invoices

```http
GET /api/v1/invoices?status=overdue&per_page=1
```

Response `200`:

```json
{
  "data": [
    {
      "id": "8928c468-ec77-4a6c-afc6-436a3e400b59",
      "invoice_number": "INV-44E670033750",
      "lease_id": "8e3654e7-b018-496d-a3e0-bfa9c0de49b0",
      "property_id": "08e5b9b9-1eb3-4995-a3aa-70650363f5e6",
      "tenant_id": "d9735667-35d7-4d2c-8524-658e49694826",
      "kind": "rent",
      "parent_invoice_id": null,
      "description": "Rent 2026-11-11 to 2026-12-10",
      "period_start": "2026-11-11",
      "period_end": "2026-12-10",
      "due_date": "2026-11-11",
      "amount": "47500.00",
      "amount_paid": "0.00",
      "status": "open",
      "created_at": "2026-12-11T05:28:21.653118Z"
    }
  ],
  "page": 1,
  "per_page": 1,
  "total": 1
}
```

### Record a payment

```http
POST /api/v1/payments
Idempotency-Key: smoke-payment-0001

{
  "invoice_id": "8928c468-ec77-4a6c-afc6-436a3e400b59",
  "amount": "100.00",
  "method": "bank_transfer",
  "reference": "SMOKE-1"
}
```

Response `201`:

```json
{
  "id": "787b19b1-781f-45c4-ab22-0559fcdd509b",
  "receipt_number": "RCT-A6861E858AB5",
  "invoice_id": "8928c468-ec77-4a6c-afc6-436a3e400b59",
  "lease_id": "8e3654e7-b018-496d-a3e0-bfa9c0de49b0",
  "property_id": "08e5b9b9-1eb3-4995-a3aa-70650363f5e6",
  "tenant_id": "d9735667-35d7-4d2c-8524-658e49694826",
  "amount": "100.00",
  "method": "bank_transfer",
  "reference": "SMOKE-1",
  "idempotency_key": "smoke-payment-0001",
  "status": "recorded",
  "paid_on": "2026-12-11",
  "recorded_by": "e4cf64b1-35a2-45f6-a3c9-ca8fd6e9e3a0",
  "reversed_at": null,
  "reversal_reason": null,
  "created_at": "2026-12-11T05:28:26.083813941Z"
}
```

### Error: overpayment

```http
POST /api/v1/payments
Idempotency-Key: smoke-payment-0002

{
  "invoice_id": "8928c468-ec77-4a6c-afc6-436a3e400b59",
  "amount": "999999999",
  "method": "bank_transfer",
  "reference": "SMOKE-1"
}
```

Response `422`:

```json
{
  "error": {
    "code": "unprocessable",
    "message": "Payment exceeds the outstanding balance of 47400.00"
  }
}
```

### Error: validation

```http
POST /api/v1/properties

{
  "code": "X",
  "name": "",
  "property_type": "residential",
  "address_line": "a",
  "city": "b",
  "country": "c",
  "currency": "PKR"
}
```

Response `422`:

```json
{
  "error": {
    "code": "validation_failed",
    "message": "Request validation failed",
    "details": {
      "code": [
        {
          "code": "length",
          "message": null,
          "params": {
            "max": 20,
            "min": 2,
            "value": "X"
          }
        }
      ],
      "name": [
        {
          "code": "blank",
          "message": "must not be blank",
          "params": {
            "value": ""
          }
        }
      ]
    }
  }
}
```

### Lease balance

```http
GET /api/v1/leases/8e3654e7-b018-496d-a3e0-bfa9c0de49b0/balance
```

Response `200`:

```json
[
  {
    "currency": "PKR",
    "due_now": "97275.00",
    "overdue": "47400.00",
    "upcoming": "427500.00",
    "total_paid": "47600.00",
    "as_of": "2026-12-11"
  }
]
```

### Occupancy report

```http
GET /api/v1/reports/occupancy
```

Response `200`:

```json
{
  "as_of": "2026-12-11",
  "totals": {
    "property_id": "00000000-0000-0000-0000-000000000000",
    "property_name": "All properties",
    "total_units": 13,
    "occupied": 3,
    "reserved": 0,
    "maintenance": 0,
    "available": 10,
    "occupancy_rate": "23.08"
  },
  "properties": [
    {
      "property_id": "26aa1349-484d-4853-9765-d230a89b6e35",
      "property_name": "Central Business Plaza",
      "total_units": 3,
      "occupied": 0,
      "reserved": 0,
      "maintenance": 0,
      "available": 3,
      "occupancy_rate": "0.00"
    },
    {
      "property_id": "08e5b9b9-1eb3-4995-a3aa-70650363f5e6",
      "property_name": "Garden Court",
      "total_units": 4,
      "occupied": 1,
      "reserved": 0,
      "maintenance": 0,
      "available": 3,
      "occupancy_rate": "25.00"
    },
    {
      "property_id": "9b3d8e4b-0b6b-4615-87ee-c97f85ed0c10",
      "property_name": "Harbor View Residences",
      "total_units": 6,
      "occupied": 2,
      "reserved": 0,
      "maintenance": 0,
      "available": 4,
      "occupancy_rate": "33.33"
    }
  ]
}
```

### Financial summary

```http
GET /api/v1/reports/financial
```

Response `200`:

```json
[
  {
    "currency": "PKR",
    "invoiced": "1742375.00",
    "collected": "907600.00",
    "outstanding": "122275.00",
    "overdue": "47400.00",
    "late_fees_invoiced": "2375.00",
    "deposits_held": "290000.00",
    "deposits_refunded": "0"
  }
]
```

### Maintenance request with work order

```http
GET /api/v1/maintenance/70d95990-5cf7-4b78-9dc4-f0ca02795cf7
```

Response `200`:

```json
{
  "request": {
    "id": "70d95990-5cf7-4b78-9dc4-f0ca02795cf7",
    "ticket_number": "MR-657BC442583A",
    "property_id": "9b3d8e4b-0b6b-4615-87ee-c97f85ed0c10",
    "unit_id": "bcddff7b-c658-4952-9016-a3150dde103e",
    "tenant_id": "5673f4d2-5960-4017-adb9-13dc7b06c04c",
    "requested_by": "d5e3372e-0a2a-4a2a-8837-2b042573dc1c",
    "category": "electrical",
    "priority": "medium",
    "title": "Bedroom socket not working",
    "description": "No power on one wall socket.",
    "status": "assigned",
    "confirmed_at": null,
    "confirmation_note": null,
    "version": 2,
    "created_at": "2026-12-11T05:28:21.686205Z"
  },
  "location": {
    "property_name": "Harbor View Residences",
    "address_line": "6 Demo Street",
    "city": "Karachi",
    "unit_number": "A-101"
  },
  "work_orders": [
    {
      "id": "ca3d1e90-94ca-4be4-b6b4-c222a22f2a6c",
      "order_number": "WO-728F326D64BD",
      "request_id": "70d95990-5cf7-4b78-9dc4-f0ca02795cf7",
      "property_id": "9b3d8e4b-0b6b-4615-87ee-c97f85ed0c10",
      "technician_id": "8a1b578c-6468-48bd-bd25-60f6569ace96",
      "vendor_id": null,
      "status": "assigned",
      "instructions": null,
      "scheduled_for": null,
      "estimated_cost": "1500.00",
      "actual_cost": null,
      "started_at": null,
      "completed_at": null,
      "created_at": "2026-12-11T05:28:21.690158Z"
    }
  ],
  "updates": [
    {
      "id": "e816b62c-222c-4e7e-b2b0-8445680a16c3",
      "request_id": "70d95990-5cf7-4b78-9dc4-f0ca02795cf7",
      "actor_id": "d5e3372e-0a2a-4a2a-8837-2b042573dc1c",
      "from_status": null,
      "to_status": "submitted",
      "note": null,
      "created_at": "2026-12-11T05:28:21.686476Z"
    },
    {
      "id": "ef6782c8-8f3d-4a68-8454-330f730e7388",
      "request_id": "70d95990-5cf7-4b78-9dc4-f0ca02795cf7",
      "actor_id": "6171e0f0-212b-4207-be82-038e6e9c2bc0",
      "from_status": "submitted",
      "to_status": "assigned",
      "note": "Work order WO-728F326D64BD",
      "created_at": "2026-12-11T05:28:21.690747Z"
    }
  ]
}
```

### Notifications

```http
GET /api/v1/notifications?per_page=2
```

Response `200`:

```json
{
  "data": [
    {
      "id": "0190ab73-87c7-4e3a-8821-84be5abcc68f",
      "user_id": "d5e3372e-0a2a-4a2a-8837-2b042573dc1c",
      "kind": "maintenance_status",
      "title": "Maintenance update",
      "body": "MR-657BC442583A is now assigned.",
      "entity_type": "maintenance_request",
      "entity_id": "70d95990-5cf7-4b78-9dc4-f0ca02795cf7",
      "dedupe_key": "maintenance_status:70d95990-5cf7-4b78-9dc4-f0ca02795cf7:a07ae2b4-14fe-4b12-ad6e-1d34e07bc521",
      "read_at": null,
      "created_at": "2026-12-11T05:28:21.690995Z"
    },
    {
      "id": "e3b4ecfb-af54-4b72-915e-9c8e85b11271",
      "user_id": "d5e3372e-0a2a-4a2a-8837-2b042573dc1c",
      "kind": "maintenance_status",
      "title": "Maintenance update",
      "body": "MR-657BC442583A is now submitted.",
      "entity_type": "maintenance_request",
      "entity_id": "70d95990-5cf7-4b78-9dc4-f0ca02795cf7",
      "dedupe_key": "maintenance_status:70d95990-5cf7-4b78-9dc4-f0ca02795cf7:1bf3f384-28ed-470e-b694-1868da9d2012",
      "read_at": null,
      "created_at": "2026-12-11T05:28:21.686698Z"
    }
  ],
  "page": 1,
  "per_page": 2,
  "total": 14
}
```
