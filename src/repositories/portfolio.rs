use diesel::prelude::*;
use uuid::Uuid;

use super::{order_by, paginate, Scope};
use crate::dto::common::{ListParams, Order, Page};
use crate::errors::{AppError, AppResult};
use crate::models::*;
use crate::schema::*;

pub fn scope_for_user(c: &mut PgConnection, user: Uuid, relationship: &str) -> AppResult<Scope> {
    let today = chrono::Utc::now().date_naive();
    let ids = property_assignments::table
        .filter(property_assignments::user_id.eq(user))
        .filter(property_assignments::relationship.eq(relationship))
        .filter(property_assignments::start_date.le(today))
        .filter(property_assignments::end_date.is_null().or(property_assignments::end_date.ge(today)))
        .select(property_assignments::property_id)
        .load(c)?;
    Ok(Scope::Properties(ids))
}

pub fn property(c: &mut PgConnection, id: Uuid) -> AppResult<Property> {
    properties::table.find(id).select(Property::as_select()).first(c).optional()?.ok_or(AppError::NotFound("Property"))
}

pub fn unit(c: &mut PgConnection, id: Uuid) -> AppResult<Unit> {
    units::table.find(id).select(Unit::as_select()).first(c).optional()?.ok_or(AppError::NotFound("Unit"))
}

/// Locks the unit row so that lease changes on it are serialised.
pub fn lock_unit(c: &mut PgConnection, id: Uuid) -> AppResult<Unit> {
    units::table.find(id).select(Unit::as_select()).for_update().first(c).optional()?.ok_or(AppError::NotFound("Unit"))
}

pub fn list_properties(c: &mut PgConnection, scope: &Scope, p: &ListParams) -> AppResult<Page<Property>> {
    let key = p.sort_key("name");
    if !["name", "code", "city", "created_at"].contains(&key) {
        return Err(p.bad_sort());
    }
    let build = || {
        let mut q = properties::table.into_boxed::<diesel::pg::Pg>();
        if let Some(ids) = scope.ids() {
            q = q.filter(properties::id.eq_any(ids));
        }
        if let Some(s) = &p.status {
            q = q.filter(properties::status.eq(s.clone()));
        }
        if let Some(l) = p.like() {
            q = q.filter(
                properties::name.ilike(l.clone()).or(properties::code.ilike(l.clone())).or(properties::city.ilike(l)),
            );
        }
        q
    };
    let d = p.desc(Order::Asc);
    paginate!(c, p, build, |q: properties::BoxedQuery<'static, diesel::pg::Pg>| {
        let q = q.select(Property::as_select());
        match key {
            "code" => order_by!(q, properties::code, d, properties::id),
            "city" => order_by!(q, properties::city, d, properties::id),
            "created_at" => order_by!(q, properties::created_at, d, properties::id),
            _ => order_by!(q, properties::name, d, properties::id),
        }
    })
}

pub fn list_units(c: &mut PgConnection, scope: &Scope, p: &ListParams) -> AppResult<Page<Unit>> {
    let key = p.sort_key("unit_number");
    if !["unit_number", "market_rent", "created_at"].contains(&key) {
        return Err(p.bad_sort());
    }
    let build = || {
        let mut q = units::table.into_boxed::<diesel::pg::Pg>();
        if let Some(ids) = scope.ids() {
            q = q.filter(units::property_id.eq_any(ids));
        }
        if let Some(v) = p.property_id {
            q = q.filter(units::property_id.eq(v));
        }
        if let Some(s) = &p.status {
            q = q.filter(units::status.eq(s.clone()));
        }
        if let Some(l) = p.like() {
            q = q.filter(units::unit_number.ilike(l));
        }
        q
    };
    let d = p.desc(Order::Asc);
    paginate!(c, p, build, |q: units::BoxedQuery<'static, diesel::pg::Pg>| {
        let q = q.select(Unit::as_select());
        match key {
            "market_rent" => order_by!(q, units::market_rent, d, units::id),
            "created_at" => order_by!(q, units::created_at, d, units::id),
            _ => order_by!(q, units::unit_number, d, units::id),
        }
    })
}

pub fn property_amenities_of(c: &mut PgConnection, id: Uuid) -> AppResult<Vec<Amenity>> {
    Ok(property_amenities::table
        .inner_join(amenities::table)
        .filter(property_amenities::property_id.eq(id))
        .order(amenities::name)
        .select(Amenity::as_select())
        .load(c)?)
}

pub fn unit_amenities_of(c: &mut PgConnection, id: Uuid) -> AppResult<Vec<Amenity>> {
    Ok(unit_amenities::table
        .inner_join(amenities::table)
        .filter(unit_amenities::unit_id.eq(id))
        .order(amenities::name)
        .select(Amenity::as_select())
        .load(c)?)
}
