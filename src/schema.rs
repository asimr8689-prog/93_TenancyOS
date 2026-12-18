// @generated automatically by Diesel CLI.

diesel::table! {
    amenities (id) {
        id -> Uuid,
        name -> Text,
    }
}

diesel::table! {
    audit_logs (id) {
        id -> Uuid,
        actor_id -> Nullable<Uuid>,
        action -> Text,
        entity_type -> Text,
        entity_id -> Nullable<Uuid>,
        property_id -> Nullable<Uuid>,
        detail -> Jsonb,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    buildings (id) {
        id -> Uuid,
        property_id -> Uuid,
        name -> Text,
        floors -> Int4,
    }
}

diesel::table! {
    damage_reports (id) {
        id -> Uuid,
        inspection_id -> Uuid,
        property_id -> Uuid,
        description -> Text,
        severity -> Text,
        estimated_cost -> Numeric,
        status -> Text,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    deposit_transactions (id) {
        id -> Uuid,
        lease_id -> Uuid,
        property_id -> Uuid,
        kind -> Text,
        amount -> Numeric,
        reason -> Text,
        reference -> Nullable<Text>,
        damage_report_id -> Nullable<Uuid>,
        recorded_by -> Uuid,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    inspection_items (id) {
        id -> Uuid,
        inspection_id -> Uuid,
        area -> Text,
        item -> Text,
        condition -> Nullable<Text>,
        notes -> Nullable<Text>,
    }
}

diesel::table! {
    inspections (id) {
        id -> Uuid,
        property_id -> Uuid,
        unit_id -> Uuid,
        lease_id -> Nullable<Uuid>,
        inspection_type -> Text,
        scheduled_date -> Date,
        status -> Text,
        inspector_id -> Nullable<Uuid>,
        overall_condition -> Nullable<Text>,
        notes -> Nullable<Text>,
        completed_at -> Nullable<Timestamptz>,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    invoices (id) {
        id -> Uuid,
        invoice_number -> Text,
        lease_id -> Uuid,
        property_id -> Uuid,
        tenant_id -> Uuid,
        kind -> Text,
        parent_invoice_id -> Nullable<Uuid>,
        description -> Text,
        period_start -> Nullable<Date>,
        period_end -> Nullable<Date>,
        due_date -> Date,
        amount -> Numeric,
        amount_paid -> Numeric,
        status -> Text,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    lease_documents (id) {
        id -> Uuid,
        lease_id -> Uuid,
        document_type -> Text,
        filename -> Text,
        content_type -> Text,
        size_bytes -> Int8,
        storage_reference -> Text,
        uploaded_by -> Uuid,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    lease_history (id) {
        id -> Uuid,
        lease_id -> Uuid,
        action -> Text,
        from_status -> Nullable<Text>,
        to_status -> Text,
        detail -> Nullable<Text>,
        actor_id -> Nullable<Uuid>,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    leases (id) {
        id -> Uuid,
        lease_number -> Text,
        property_id -> Uuid,
        unit_id -> Uuid,
        tenant_id -> Uuid,
        start_date -> Date,
        end_date -> Date,
        rent_amount -> Numeric,
        payment_frequency -> Text,
        security_deposit -> Numeric,
        late_fee_type -> Text,
        late_fee_value -> Numeric,
        grace_days -> Int4,
        status -> Text,
        renewed_from -> Nullable<Uuid>,
        terminated_on -> Nullable<Date>,
        termination_reason -> Nullable<Text>,
        version -> Int4,
        created_by -> Uuid,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    maintenance_requests (id) {
        id -> Uuid,
        ticket_number -> Text,
        property_id -> Uuid,
        unit_id -> Uuid,
        tenant_id -> Nullable<Uuid>,
        requested_by -> Uuid,
        category -> Text,
        priority -> Text,
        title -> Text,
        description -> Text,
        status -> Text,
        confirmed_at -> Nullable<Timestamptz>,
        confirmation_note -> Nullable<Text>,
        version -> Int4,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    maintenance_updates (id) {
        id -> Uuid,
        request_id -> Uuid,
        actor_id -> Uuid,
        from_status -> Nullable<Text>,
        to_status -> Text,
        note -> Nullable<Text>,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    notifications (id) {
        id -> Uuid,
        user_id -> Uuid,
        kind -> Text,
        title -> Text,
        body -> Text,
        entity_type -> Nullable<Text>,
        entity_id -> Nullable<Uuid>,
        dedupe_key -> Text,
        read_at -> Nullable<Timestamptz>,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    payments (id) {
        id -> Uuid,
        receipt_number -> Text,
        invoice_id -> Uuid,
        lease_id -> Uuid,
        property_id -> Uuid,
        tenant_id -> Uuid,
        amount -> Numeric,
        method -> Text,
        reference -> Nullable<Text>,
        idempotency_key -> Text,
        status -> Text,
        paid_on -> Date,
        recorded_by -> Uuid,
        reversed_at -> Nullable<Timestamptz>,
        reversal_reason -> Nullable<Text>,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    properties (id) {
        id -> Uuid,
        code -> Text,
        name -> Text,
        property_type -> Text,
        address_line -> Text,
        city -> Text,
        region -> Nullable<Text>,
        postal_code -> Nullable<Text>,
        country -> Text,
        description -> Nullable<Text>,
        currency -> Text,
        status -> Text,
        version -> Int4,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    property_amenities (property_id, amenity_id) {
        property_id -> Uuid,
        amenity_id -> Uuid,
    }
}

diesel::table! {
    property_assignments (id) {
        id -> Uuid,
        property_id -> Uuid,
        user_id -> Uuid,
        relationship -> Text,
        ownership_percent -> Nullable<Numeric>,
        start_date -> Date,
        end_date -> Nullable<Date>,
    }
}

diesel::table! {
    rooms (id) {
        id -> Uuid,
        unit_id -> Uuid,
        name -> Text,
        room_type -> Text,
        area_sqm -> Nullable<Numeric>,
    }
}

diesel::table! {
    sessions (id) {
        id -> Uuid,
        user_id -> Uuid,
        expires_at -> Timestamptz,
        revoked_at -> Nullable<Timestamptz>,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    tenant_events (id) {
        id -> Uuid,
        tenant_id -> Uuid,
        property_id -> Nullable<Uuid>,
        event_type -> Text,
        detail -> Text,
        actor_id -> Nullable<Uuid>,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    tenant_properties (tenant_id, property_id) {
        tenant_id -> Uuid,
        property_id -> Uuid,
        relationship -> Text,
        since -> Date,
    }
}

diesel::table! {
    tenants (id) {
        id -> Uuid,
        user_id -> Nullable<Uuid>,
        full_name -> Text,
        email -> Text,
        phone -> Text,
        emergency_name -> Nullable<Text>,
        emergency_phone -> Nullable<Text>,
        emergency_relation -> Nullable<Text>,
        verification_status -> Text,
        verification_note -> Nullable<Text>,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    unit_amenities (unit_id, amenity_id) {
        unit_id -> Uuid,
        amenity_id -> Uuid,
    }
}

diesel::table! {
    units (id) {
        id -> Uuid,
        property_id -> Uuid,
        building_id -> Nullable<Uuid>,
        unit_number -> Text,
        unit_type -> Text,
        bedrooms -> Int4,
        bathrooms -> Int4,
        area_sqm -> Nullable<Numeric>,
        market_rent -> Numeric,
        status -> Text,
        version -> Int4,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    users (id) {
        id -> Uuid,
        email -> Text,
        password_hash -> Text,
        full_name -> Text,
        phone -> Nullable<Text>,
        role -> Text,
        status -> Text,
        failed_logins -> Int4,
        locked_until -> Nullable<Timestamptz>,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    vendor_costs (id) {
        id -> Uuid,
        vendor_id -> Uuid,
        property_id -> Uuid,
        work_order_id -> Nullable<Uuid>,
        description -> Text,
        amount -> Numeric,
        incurred_on -> Date,
    }
}

diesel::table! {
    vendor_services (vendor_id, category) {
        vendor_id -> Uuid,
        category -> Text,
    }
}

diesel::table! {
    vendors (id) {
        id -> Uuid,
        name -> Text,
        contact_name -> Nullable<Text>,
        email -> Nullable<Text>,
        phone -> Text,
        status -> Text,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    work_orders (id) {
        id -> Uuid,
        order_number -> Text,
        request_id -> Uuid,
        property_id -> Uuid,
        technician_id -> Nullable<Uuid>,
        vendor_id -> Nullable<Uuid>,
        status -> Text,
        instructions -> Nullable<Text>,
        scheduled_for -> Nullable<Date>,
        estimated_cost -> Nullable<Numeric>,
        actual_cost -> Nullable<Numeric>,
        started_at -> Nullable<Timestamptz>,
        completed_at -> Nullable<Timestamptz>,
        created_at -> Timestamptz,
    }
}

diesel::joinable!(audit_logs -> properties (property_id));
diesel::joinable!(audit_logs -> users (actor_id));
diesel::joinable!(buildings -> properties (property_id));
diesel::joinable!(damage_reports -> inspections (inspection_id));
diesel::joinable!(damage_reports -> properties (property_id));
diesel::joinable!(deposit_transactions -> damage_reports (damage_report_id));
diesel::joinable!(deposit_transactions -> leases (lease_id));
diesel::joinable!(deposit_transactions -> properties (property_id));
diesel::joinable!(deposit_transactions -> users (recorded_by));
diesel::joinable!(inspection_items -> inspections (inspection_id));
diesel::joinable!(inspections -> leases (lease_id));
diesel::joinable!(inspections -> users (inspector_id));
diesel::joinable!(invoices -> leases (lease_id));
diesel::joinable!(invoices -> properties (property_id));
diesel::joinable!(invoices -> tenants (tenant_id));
diesel::joinable!(lease_documents -> leases (lease_id));
diesel::joinable!(lease_documents -> users (uploaded_by));
diesel::joinable!(lease_history -> leases (lease_id));
diesel::joinable!(lease_history -> users (actor_id));
diesel::joinable!(leases -> tenants (tenant_id));
diesel::joinable!(leases -> users (created_by));
diesel::joinable!(maintenance_requests -> tenants (tenant_id));
diesel::joinable!(maintenance_requests -> users (requested_by));
diesel::joinable!(maintenance_updates -> maintenance_requests (request_id));
diesel::joinable!(maintenance_updates -> users (actor_id));
diesel::joinable!(notifications -> users (user_id));
diesel::joinable!(payments -> invoices (invoice_id));
diesel::joinable!(payments -> leases (lease_id));
diesel::joinable!(payments -> properties (property_id));
diesel::joinable!(payments -> tenants (tenant_id));
diesel::joinable!(payments -> users (recorded_by));
diesel::joinable!(property_amenities -> amenities (amenity_id));
diesel::joinable!(property_amenities -> properties (property_id));
diesel::joinable!(property_assignments -> properties (property_id));
diesel::joinable!(property_assignments -> users (user_id));
diesel::joinable!(rooms -> units (unit_id));
diesel::joinable!(sessions -> users (user_id));
diesel::joinable!(tenant_events -> properties (property_id));
diesel::joinable!(tenant_events -> tenants (tenant_id));
diesel::joinable!(tenant_events -> users (actor_id));
diesel::joinable!(tenant_properties -> properties (property_id));
diesel::joinable!(tenant_properties -> tenants (tenant_id));
diesel::joinable!(tenants -> users (user_id));
diesel::joinable!(unit_amenities -> amenities (amenity_id));
diesel::joinable!(unit_amenities -> units (unit_id));
diesel::joinable!(units -> properties (property_id));
diesel::joinable!(vendor_costs -> properties (property_id));
diesel::joinable!(vendor_costs -> vendors (vendor_id));
diesel::joinable!(vendor_costs -> work_orders (work_order_id));
diesel::joinable!(vendor_services -> vendors (vendor_id));
diesel::joinable!(work_orders -> maintenance_requests (request_id));
diesel::joinable!(work_orders -> properties (property_id));
diesel::joinable!(work_orders -> users (technician_id));
diesel::joinable!(work_orders -> vendors (vendor_id));

diesel::allow_tables_to_appear_in_same_query!(
    amenities,
    audit_logs,
    buildings,
    damage_reports,
    deposit_transactions,
    inspection_items,
    inspections,
    invoices,
    lease_documents,
    lease_history,
    leases,
    maintenance_requests,
    maintenance_updates,
    notifications,
    payments,
    properties,
    property_amenities,
    property_assignments,
    rooms,
    sessions,
    tenant_events,
    tenant_properties,
    tenants,
    unit_amenities,
    units,
    users,
    vendor_costs,
    vendor_services,
    vendors,
    work_orders,
);
