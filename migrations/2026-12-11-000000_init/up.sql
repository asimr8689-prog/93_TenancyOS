CREATE EXTENSION IF NOT EXISTS btree_gist;

CREATE TABLE users (
    id uuid PRIMARY KEY,
    email text NOT NULL UNIQUE CHECK (email = lower(email)),
    password_hash text NOT NULL,
    full_name text NOT NULL,
    phone text,
    role text NOT NULL CHECK (role IN ('admin','owner','manager','finance','coordinator','technician','tenant','auditor')),
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active','suspended','deactivated')),
    failed_logins int NOT NULL DEFAULT 0,
    locked_until timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE sessions (
    id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    expires_at timestamptz NOT NULL,
    revoked_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX sessions_user_idx ON sessions(user_id);

CREATE TABLE properties (
    id uuid PRIMARY KEY,
    code text NOT NULL UNIQUE,
    name text NOT NULL,
    property_type text NOT NULL CHECK (property_type IN ('residential','commercial','mixed_use','industrial')),
    address_line text NOT NULL,
    city text NOT NULL,
    region text,
    postal_code text,
    country text NOT NULL,
    description text,
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active','under_renovation','inactive')),
    version int NOT NULL DEFAULT 1,
    created_at timestamptz NOT NULL DEFAULT now()
);

-- Ownership and management records; also the source of property-level access.
CREATE TABLE property_assignments (
    id uuid PRIMARY KEY,
    property_id uuid NOT NULL REFERENCES properties(id) ON DELETE CASCADE,
    user_id uuid NOT NULL REFERENCES users(id),
    relationship text NOT NULL CHECK (relationship IN ('owner','manager','finance','maintenance','auditor')),
    ownership_percent numeric(5,2) CHECK (ownership_percent > 0 AND ownership_percent <= 100),
    start_date date NOT NULL,
    end_date date,
    CHECK (end_date IS NULL OR end_date >= start_date)
);
CREATE UNIQUE INDEX property_assignments_active_uq ON property_assignments(property_id, user_id, relationship) WHERE end_date IS NULL;
CREATE INDEX property_assignments_user_idx ON property_assignments(user_id);

CREATE TABLE buildings (
    id uuid PRIMARY KEY,
    property_id uuid NOT NULL REFERENCES properties(id) ON DELETE CASCADE,
    name text NOT NULL,
    floors int NOT NULL CHECK (floors > 0),
    UNIQUE (property_id, name),
    UNIQUE (id, property_id)
);

CREATE TABLE units (
    id uuid PRIMARY KEY,
    property_id uuid NOT NULL REFERENCES properties(id),
    building_id uuid,
    unit_number text NOT NULL,
    unit_type text NOT NULL CHECK (unit_type IN ('apartment','house','studio','office','retail','warehouse','parking','room')),
    bedrooms int NOT NULL DEFAULT 0 CHECK (bedrooms >= 0),
    bathrooms int NOT NULL DEFAULT 0 CHECK (bathrooms >= 0),
    area_sqm numeric(10,2) CHECK (area_sqm > 0),
    market_rent numeric(12,2) NOT NULL CHECK (market_rent >= 0),
    status text NOT NULL DEFAULT 'available' CHECK (status IN ('available','reserved','occupied','maintenance','inactive')),
    version int NOT NULL DEFAULT 1,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (property_id, unit_number),
    UNIQUE (id, property_id),
    FOREIGN KEY (building_id, property_id) REFERENCES buildings(id, property_id)
);
CREATE INDEX units_property_status_idx ON units(property_id, status);

CREATE TABLE rooms (
    id uuid PRIMARY KEY,
    unit_id uuid NOT NULL REFERENCES units(id) ON DELETE CASCADE,
    name text NOT NULL,
    room_type text NOT NULL,
    area_sqm numeric(10,2) CHECK (area_sqm > 0),
    UNIQUE (unit_id, name)
);

CREATE TABLE amenities (
    id uuid PRIMARY KEY,
    name text NOT NULL UNIQUE
);
CREATE TABLE property_amenities (
    property_id uuid NOT NULL REFERENCES properties(id) ON DELETE CASCADE,
    amenity_id uuid NOT NULL REFERENCES amenities(id),
    PRIMARY KEY (property_id, amenity_id)
);
CREATE TABLE unit_amenities (
    unit_id uuid NOT NULL REFERENCES units(id) ON DELETE CASCADE,
    amenity_id uuid NOT NULL REFERENCES amenities(id),
    PRIMARY KEY (unit_id, amenity_id)
);

CREATE TABLE tenants (
    id uuid PRIMARY KEY,
    user_id uuid UNIQUE REFERENCES users(id),
    full_name text NOT NULL,
    email text NOT NULL,
    phone text NOT NULL,
    emergency_name text,
    emergency_phone text,
    emergency_relation text,
    verification_status text NOT NULL DEFAULT 'unverified' CHECK (verification_status IN ('unverified','pending','verified','rejected')),
    verification_note text,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE tenant_properties (
    tenant_id uuid NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    property_id uuid NOT NULL REFERENCES properties(id),
    relationship text NOT NULL CHECK (relationship IN ('applicant','resident','former')),
    since date NOT NULL,
    PRIMARY KEY (tenant_id, property_id)
);
CREATE INDEX tenant_properties_property_idx ON tenant_properties(property_id);

CREATE TABLE tenant_events (
    id uuid PRIMARY KEY,
    tenant_id uuid NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    property_id uuid REFERENCES properties(id),
    event_type text NOT NULL,
    detail text NOT NULL,
    actor_id uuid REFERENCES users(id),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX tenant_events_tenant_idx ON tenant_events(tenant_id, created_at);

CREATE TABLE leases (
    id uuid PRIMARY KEY,
    lease_number text NOT NULL UNIQUE,
    property_id uuid NOT NULL,
    unit_id uuid NOT NULL,
    tenant_id uuid NOT NULL REFERENCES tenants(id),
    start_date date NOT NULL,
    end_date date NOT NULL,
    rent_amount numeric(12,2) NOT NULL CHECK (rent_amount > 0),
    payment_frequency text NOT NULL CHECK (payment_frequency IN ('monthly','quarterly','semiannual','annual')),
    security_deposit numeric(12,2) NOT NULL CHECK (security_deposit >= 0),
    late_fee_type text NOT NULL CHECK (late_fee_type IN ('none','flat','percent')),
    late_fee_value numeric(12,2) NOT NULL CHECK (late_fee_value >= 0),
    grace_days int NOT NULL CHECK (grace_days BETWEEN 0 AND 60),
    status text NOT NULL DEFAULT 'draft' CHECK (status IN ('draft','active','expired','terminated','renewed','cancelled')),
    renewed_from uuid UNIQUE REFERENCES leases(id),
    terminated_on date,
    termination_reason text,
    version int NOT NULL DEFAULT 1,
    created_by uuid NOT NULL REFERENCES users(id),
    created_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (unit_id, property_id) REFERENCES units(id, property_id),
    CHECK (end_date > start_date),
    CHECK (terminated_on IS NULL OR (terminated_on >= start_date AND terminated_on <= end_date)),
    CHECK (late_fee_type <> 'percent' OR late_fee_value <= 100),
    -- Last line of defence against double-letting a unit, including under concurrency.
    CONSTRAINT leases_no_overlap EXCLUDE USING gist (
        unit_id WITH =,
        daterange(start_date, COALESCE(terminated_on, end_date), '[]') WITH &&
    ) WHERE (status IN ('active','expired','terminated','renewed'))
);
CREATE INDEX leases_property_status_idx ON leases(property_id, status);
CREATE INDEX leases_tenant_idx ON leases(tenant_id);
CREATE INDEX leases_end_idx ON leases(end_date) WHERE status = 'active';

CREATE TABLE lease_history (
    id uuid PRIMARY KEY,
    lease_id uuid NOT NULL REFERENCES leases(id) ON DELETE CASCADE,
    action text NOT NULL,
    from_status text,
    to_status text NOT NULL,
    detail text,
    actor_id uuid REFERENCES users(id),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX lease_history_lease_idx ON lease_history(lease_id, created_at);

CREATE TABLE lease_documents (
    id uuid PRIMARY KEY,
    lease_id uuid NOT NULL REFERENCES leases(id) ON DELETE CASCADE,
    document_type text NOT NULL,
    filename text NOT NULL,
    content_type text NOT NULL,
    size_bytes bigint NOT NULL CHECK (size_bytes > 0),
    storage_reference text NOT NULL,
    uploaded_by uuid NOT NULL REFERENCES users(id),
    created_at timestamptz NOT NULL DEFAULT now()
);

-- Rent schedule lines, late fees and other charges.
CREATE TABLE invoices (
    id uuid PRIMARY KEY,
    invoice_number text NOT NULL UNIQUE,
    lease_id uuid NOT NULL REFERENCES leases(id),
    property_id uuid NOT NULL REFERENCES properties(id),
    tenant_id uuid NOT NULL REFERENCES tenants(id),
    kind text NOT NULL CHECK (kind IN ('rent','late_fee','damage','other')),
    parent_invoice_id uuid REFERENCES invoices(id),
    description text NOT NULL,
    period_start date,
    period_end date,
    due_date date NOT NULL,
    amount numeric(12,2) NOT NULL CHECK (amount > 0),
    amount_paid numeric(12,2) NOT NULL DEFAULT 0,
    status text NOT NULL DEFAULT 'open' CHECK (status IN ('open','partially_paid','paid','void')),
    created_at timestamptz NOT NULL DEFAULT now(),
    CHECK (amount_paid >= 0 AND amount_paid <= amount),
    CHECK ((status = 'open' AND amount_paid = 0) OR (status = 'partially_paid' AND amount_paid > 0 AND amount_paid < amount)
        OR (status = 'paid' AND amount_paid = amount) OR (status = 'void' AND amount_paid = 0))
);
CREATE UNIQUE INDEX invoices_rent_period_uq ON invoices(lease_id, period_start) WHERE kind = 'rent' AND status <> 'void';
CREATE UNIQUE INDEX invoices_late_fee_uq ON invoices(parent_invoice_id) WHERE kind = 'late_fee';
CREATE INDEX invoices_property_due_idx ON invoices(property_id, status, due_date);
CREATE INDEX invoices_tenant_idx ON invoices(tenant_id);

CREATE TABLE payments (
    id uuid PRIMARY KEY,
    receipt_number text NOT NULL UNIQUE,
    invoice_id uuid NOT NULL REFERENCES invoices(id),
    lease_id uuid NOT NULL REFERENCES leases(id),
    property_id uuid NOT NULL REFERENCES properties(id),
    tenant_id uuid NOT NULL REFERENCES tenants(id),
    amount numeric(12,2) NOT NULL CHECK (amount > 0),
    method text NOT NULL CHECK (method IN ('cash','bank_transfer','cheque','card_simulated','online_simulated')),
    reference text,
    idempotency_key text NOT NULL,
    status text NOT NULL DEFAULT 'recorded' CHECK (status IN ('recorded','reversed')),
    paid_on date NOT NULL,
    recorded_by uuid NOT NULL REFERENCES users(id),
    reversed_at timestamptz,
    reversal_reason text,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (recorded_by, idempotency_key)
);
CREATE UNIQUE INDEX payments_reference_uq ON payments(property_id, method, reference) WHERE status = 'recorded' AND reference IS NOT NULL;
CREATE INDEX payments_property_date_idx ON payments(property_id, paid_on);

-- Append-only security deposit ledger.
CREATE TABLE deposit_transactions (
    id uuid PRIMARY KEY,
    lease_id uuid NOT NULL REFERENCES leases(id),
    property_id uuid NOT NULL REFERENCES properties(id),
    kind text NOT NULL CHECK (kind IN ('received','deduction','refund','transfer_in','transfer_out')),
    amount numeric(12,2) NOT NULL CHECK (amount > 0),
    reason text NOT NULL,
    reference text,
    damage_report_id uuid,
    recorded_by uuid NOT NULL REFERENCES users(id),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX deposit_lease_idx ON deposit_transactions(lease_id);
CREATE UNIQUE INDEX deposit_reference_uq ON deposit_transactions(lease_id, kind, reference) WHERE reference IS NOT NULL;
CREATE UNIQUE INDEX deposit_damage_uq ON deposit_transactions(damage_report_id) WHERE damage_report_id IS NOT NULL;

CREATE TABLE vendors (
    id uuid PRIMARY KEY,
    name text NOT NULL UNIQUE,
    contact_name text,
    email text,
    phone text NOT NULL,
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active','inactive')),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE vendor_services (
    vendor_id uuid NOT NULL REFERENCES vendors(id) ON DELETE CASCADE,
    category text NOT NULL CHECK (category IN ('plumbing','electrical','hvac','appliance','structural','pest','cleaning','security','other')),
    PRIMARY KEY (vendor_id, category)
);

CREATE TABLE maintenance_requests (
    id uuid PRIMARY KEY,
    ticket_number text NOT NULL UNIQUE,
    property_id uuid NOT NULL,
    unit_id uuid NOT NULL,
    tenant_id uuid REFERENCES tenants(id),
    requested_by uuid NOT NULL REFERENCES users(id),
    category text NOT NULL CHECK (category IN ('plumbing','electrical','hvac','appliance','structural','pest','cleaning','security','other')),
    priority text NOT NULL CHECK (priority IN ('low','medium','high','emergency')),
    title text NOT NULL,
    description text NOT NULL,
    status text NOT NULL DEFAULT 'submitted' CHECK (status IN ('submitted','triaged','assigned','in_progress','on_hold','completed','confirmed','cancelled','rejected')),
    confirmed_at timestamptz,
    confirmation_note text,
    version int NOT NULL DEFAULT 1,
    created_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (unit_id, property_id) REFERENCES units(id, property_id)
);
CREATE INDEX maintenance_property_status_idx ON maintenance_requests(property_id, status);
CREATE INDEX maintenance_tenant_idx ON maintenance_requests(tenant_id);

CREATE TABLE work_orders (
    id uuid PRIMARY KEY,
    order_number text NOT NULL UNIQUE,
    request_id uuid NOT NULL REFERENCES maintenance_requests(id),
    property_id uuid NOT NULL REFERENCES properties(id),
    technician_id uuid REFERENCES users(id),
    vendor_id uuid REFERENCES vendors(id),
    status text NOT NULL DEFAULT 'assigned' CHECK (status IN ('assigned','in_progress','on_hold','completed','cancelled')),
    instructions text,
    scheduled_for date,
    estimated_cost numeric(12,2) CHECK (estimated_cost >= 0),
    actual_cost numeric(12,2) CHECK (actual_cost >= 0),
    started_at timestamptz,
    completed_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    CHECK (technician_id IS NOT NULL OR vendor_id IS NOT NULL),
    CHECK (status <> 'completed' OR (actual_cost IS NOT NULL AND completed_at IS NOT NULL))
);
CREATE UNIQUE INDEX work_orders_one_open_uq ON work_orders(request_id) WHERE status IN ('assigned','in_progress','on_hold');
CREATE INDEX work_orders_technician_idx ON work_orders(technician_id, status);
CREATE INDEX work_orders_vendor_idx ON work_orders(vendor_id);

CREATE TABLE maintenance_updates (
    id uuid PRIMARY KEY,
    request_id uuid NOT NULL REFERENCES maintenance_requests(id) ON DELETE CASCADE,
    actor_id uuid NOT NULL REFERENCES users(id),
    from_status text,
    to_status text NOT NULL,
    note text,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX maintenance_updates_request_idx ON maintenance_updates(request_id, created_at);

CREATE TABLE vendor_costs (
    id uuid PRIMARY KEY,
    vendor_id uuid NOT NULL REFERENCES vendors(id),
    property_id uuid NOT NULL REFERENCES properties(id),
    work_order_id uuid UNIQUE REFERENCES work_orders(id),
    description text NOT NULL,
    amount numeric(12,2) NOT NULL CHECK (amount >= 0),
    incurred_on date NOT NULL
);
CREATE INDEX vendor_costs_vendor_idx ON vendor_costs(vendor_id);

CREATE TABLE inspections (
    id uuid PRIMARY KEY,
    property_id uuid NOT NULL,
    unit_id uuid NOT NULL,
    lease_id uuid REFERENCES leases(id),
    inspection_type text NOT NULL CHECK (inspection_type IN ('move_in','move_out','routine')),
    scheduled_date date NOT NULL,
    status text NOT NULL DEFAULT 'scheduled' CHECK (status IN ('scheduled','completed','cancelled')),
    inspector_id uuid REFERENCES users(id),
    overall_condition text CHECK (overall_condition IN ('excellent','good','fair','poor','damaged')),
    notes text,
    completed_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (unit_id, property_id) REFERENCES units(id, property_id)
);
CREATE INDEX inspections_property_idx ON inspections(property_id, scheduled_date);

CREATE TABLE inspection_items (
    id uuid PRIMARY KEY,
    inspection_id uuid NOT NULL REFERENCES inspections(id) ON DELETE CASCADE,
    area text NOT NULL,
    item text NOT NULL,
    condition text CHECK (condition IN ('excellent','good','fair','poor','damaged','missing')),
    notes text,
    UNIQUE (inspection_id, area, item)
);

CREATE TABLE damage_reports (
    id uuid PRIMARY KEY,
    inspection_id uuid NOT NULL REFERENCES inspections(id),
    property_id uuid NOT NULL REFERENCES properties(id),
    description text NOT NULL,
    severity text NOT NULL CHECK (severity IN ('minor','moderate','major')),
    estimated_cost numeric(12,2) NOT NULL CHECK (estimated_cost >= 0),
    status text NOT NULL DEFAULT 'reported' CHECK (status IN ('reported','charged','waived','resolved')),
    created_at timestamptz NOT NULL DEFAULT now()
);
ALTER TABLE deposit_transactions ADD FOREIGN KEY (damage_report_id) REFERENCES damage_reports(id);

CREATE TABLE notifications (
    id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind text NOT NULL,
    title text NOT NULL,
    body text NOT NULL,
    entity_type text,
    entity_id uuid,
    dedupe_key text NOT NULL,
    read_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (user_id, dedupe_key)
);
CREATE INDEX notifications_user_idx ON notifications(user_id, created_at DESC);

CREATE TABLE audit_logs (
    id uuid PRIMARY KEY,
    actor_id uuid REFERENCES users(id),
    action text NOT NULL,
    entity_type text NOT NULL,
    entity_id uuid,
    property_id uuid REFERENCES properties(id),
    detail jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX audit_property_idx ON audit_logs(property_id, created_at DESC);
CREATE INDEX audit_entity_idx ON audit_logs(entity_type, entity_id);
