use chrono::Utc;
use diesel::prelude::*;
use serde_json::json;
use uuid::Uuid;

use super::{audit, ensure_property, stale, today};
use crate::auth::{AuthUser, Permission, Role};
use crate::dto::{requests::*, responses::*};
use crate::errors::{AppError, AppResult};
use crate::models::*;
use crate::repositories::{portfolio, system};
use crate::schema::*;

pub fn create(c: &mut PgConnection, who: &AuthUser, r: PropertyInput) -> AppResult<Property> {
    who.require(Permission::CreateProperties)?;
    let currency = r.currency.to_uppercase();
    if !currency.chars().all(|ch| ch.is_ascii_uppercase()) {
        return Err(AppError::Unprocessable("currency must be a three-letter code".into()));
    }
    let property = Property {
        id: Uuid::new_v4(),
        code: r.code.trim().to_uppercase(),
        name: r.name.trim().into(),
        property_type: r.property_type.as_str().into(),
        address_line: r.address_line,
        city: r.city,
        region: r.region,
        postal_code: r.postal_code,
        country: r.country,
        description: r.description,
        currency,
        status: "active".into(),
        version: 1,
        created_at: Utc::now(),
    };
    c.transaction(|c| {
        diesel::insert_into(properties::table).values(&property).execute(c)?;
        audit(
            c,
            Some(who.id),
            "property.created",
            "property",
            property.id,
            Some(property.id),
            json!({"code": property.code}),
        )?;
        Ok(property)
    })
}

pub fn get(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<PropertyDetail> {
    who.require(Permission::ViewProperties)?;
    ensure_property(c, who, id, "Property")?;
    Ok(PropertyDetail {
        property: portfolio::property(c, id)?,
        buildings: buildings::table
            .filter(buildings::property_id.eq(id))
            .order(buildings::name)
            .select(Building::as_select())
            .load(c)?,
        amenities: portfolio::property_amenities_of(c, id)?,
        unit_count: units::table.filter(units::property_id.eq(id)).count().get_result(c)?,
    })
}

/// Loads a property the caller is allowed to modify.
fn manageable(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<Property> {
    who.require(Permission::ManageProperties)?;
    ensure_property(c, who, id, "Property")?;
    portfolio::property(c, id)
}

pub fn update(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: UpdateProperty) -> AppResult<Property> {
    c.transaction(|c| {
        let mut property = manageable(c, who, id)?;
        stale(property.version, r.version)?;
        property.name = r.name.trim().into();
        property.description = r.description;
        property.status = r.status.as_str().into();
        property.version += 1;
        let changed = diesel::update(properties::table.find(id).filter(properties::version.eq(r.version)))
            .set(&property)
            .execute(c)?;
        if changed == 0 {
            return Err(AppError::Conflict("Property was changed by someone else".into()));
        }
        audit(c, Some(who.id), "property.updated", "property", id, Some(id), json!({"status": property.status}))?;
        Ok(property)
    })
}

pub fn assignments(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<Vec<Assignment>> {
    who.require(Permission::ViewProperties)?;
    ensure_property(c, who, id, "Property")?;
    Ok(property_assignments::table
        .filter(property_assignments::property_id.eq(id))
        .order(property_assignments::start_date)
        .select(Assignment::as_select())
        .load(c)?)
}

/// Granting property access is an administrator action.
pub fn assign(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: CreateAssignment) -> AppResult<Assignment> {
    who.require(Permission::ManageUsers)?;
    c.transaction(|c| {
        // Lock the property so concurrent grants cannot push ownership past 100%.
        properties::table
            .find(id)
            .select(properties::id)
            .for_update()
            .first::<Uuid>(c)
            .optional()?
            .ok_or(AppError::NotFound("Property"))?;
        let user = system::user(c, r.user_id)?;
        let required = Role::parse(&user.role).and_then(Role::assignment);
        if required != Some(r.relationship.as_str()) {
            return Err(AppError::Unprocessable(format!(
                "A user with role '{}' cannot hold a '{}' assignment",
                user.role,
                r.relationship.as_str()
            )));
        }
        if r.relationship == Relationship::Owner {
            if let Some(pct) = r.ownership_percent {
                let current: Vec<Option<rust_decimal::Decimal>> = property_assignments::table
                    .filter(property_assignments::property_id.eq(id))
                    .filter(property_assignments::relationship.eq("owner"))
                    .filter(property_assignments::end_date.is_null())
                    .select(property_assignments::ownership_percent)
                    .load(c)?;
                let total: rust_decimal::Decimal = current.into_iter().flatten().sum();
                if total + pct > rust_decimal::Decimal::from(100) {
                    return Err(AppError::Unprocessable("Total ownership would exceed 100%".into()));
                }
            }
        } else if r.ownership_percent.is_some() {
            return Err(AppError::Unprocessable("ownership_percent applies to owners only".into()));
        }
        let row = Assignment {
            id: Uuid::new_v4(),
            property_id: id,
            user_id: user.id,
            relationship: r.relationship.as_str().into(),
            ownership_percent: r.ownership_percent,
            start_date: r.start_date.unwrap_or_else(today),
            end_date: None,
        };
        diesel::insert_into(property_assignments::table).values(&row).execute(c)?;
        audit(
            c,
            Some(who.id),
            "property.assigned",
            "assignment",
            row.id,
            Some(id),
            json!({"user_id": user.id, "relationship": row.relationship}),
        )?;
        Ok(row)
    })
}

/// Ends an assignment, keeping it as an ownership/management record. Access stops immediately.
pub fn end_assignment(c: &mut PgConnection, who: &AuthUser, property: Uuid, id: Uuid) -> AppResult<Assignment> {
    who.require(Permission::ManageUsers)?;
    c.transaction(|c| {
        let mut row: Assignment = property_assignments::table
            .find(id)
            .filter(property_assignments::property_id.eq(property))
            .select(Assignment::as_select())
            .for_update()
            .first(c)
            .optional()?
            .ok_or(AppError::NotFound("Assignment"))?;
        if row.end_date.is_some() {
            return Err(AppError::Conflict("Assignment has already ended".into()));
        }
        // end_date is inclusive, so yesterday revokes access today.
        let yesterday = today().pred_opt().unwrap_or_else(today);
        if row.start_date > yesterday {
            diesel::delete(property_assignments::table.find(id)).execute(c)?;
            row.end_date = Some(row.start_date);
        } else {
            row.end_date = Some(yesterday);
            diesel::update(property_assignments::table.find(id)).set(&row).execute(c)?;
        }
        audit(
            c,
            Some(who.id),
            "property.unassigned",
            "assignment",
            id,
            Some(property),
            json!({"user_id": row.user_id}),
        )?;
        Ok(row)
    })
}

pub fn add_building(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: CreateBuilding) -> AppResult<Building> {
    manageable(c, who, id)?;
    let row = Building { id: Uuid::new_v4(), property_id: id, name: r.name.trim().into(), floors: r.floors };
    diesel::insert_into(buildings::table).values(&row).execute(c)?;
    Ok(row)
}

pub fn add_unit(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: UnitInput) -> AppResult<Unit> {
    c.transaction(|c| {
        manageable(c, who, id)?;
        if let Some(b) = r.building_id {
            let ok: i64 = buildings::table.find(b).filter(buildings::property_id.eq(id)).count().get_result(c)?;
            if ok == 0 {
                return Err(AppError::Unprocessable("Building does not belong to this property".into()));
            }
        }
        let unit = Unit {
            id: Uuid::new_v4(),
            property_id: id,
            building_id: r.building_id,
            unit_number: r.unit_number.trim().into(),
            unit_type: r.unit_type.as_str().into(),
            bedrooms: r.bedrooms,
            bathrooms: r.bathrooms,
            area_sqm: r.area_sqm,
            market_rent: r.market_rent,
            status: "available".into(),
            version: 1,
            created_at: Utc::now(),
        };
        diesel::insert_into(units::table).values(&unit).execute(c)?;
        audit(c, Some(who.id), "unit.created", "unit", unit.id, Some(id), json!({"unit_number": unit.unit_number}))?;
        Ok(unit)
    })
}

pub fn get_unit(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<UnitDetail> {
    who.require(Permission::ViewProperties)?;
    let unit = portfolio::unit(c, id)?;
    ensure_property(c, who, unit.property_id, "Unit")?;
    Ok(UnitDetail {
        rooms: rooms::table.filter(rooms::unit_id.eq(id)).order(rooms::name).select(Room::as_select()).load(c)?,
        amenities: portfolio::unit_amenities_of(c, id)?,
        unit,
    })
}

fn manageable_unit(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<Unit> {
    who.require(Permission::ManageProperties)?;
    let unit = portfolio::lock_unit(c, id)?;
    ensure_property(c, who, unit.property_id, "Unit")?;
    Ok(unit)
}

pub fn update_unit(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: UpdateUnit) -> AppResult<Unit> {
    c.transaction(|c| {
        let mut unit = manageable_unit(c, who, id)?;
        stale(unit.version, r.version)?;
        unit.market_rent = r.market_rent;
        if let Some(status) = r.status {
            let leased = super::leases::has_current_or_future_lease(c, id)?;
            if leased && status != ManualUnitStatus::Available {
                return Err(AppError::Conflict("Unit has a current or upcoming lease".into()));
            }
            if !leased {
                unit.status = status.as_str().into();
            }
        }
        unit.version += 1;
        diesel::update(units::table.find(id)).set(&unit).execute(c)?;
        audit(c, Some(who.id), "unit.updated", "unit", id, Some(unit.property_id), json!({"status": unit.status}))?;
        Ok(unit)
    })
}

pub fn add_room(c: &mut PgConnection, who: &AuthUser, unit: Uuid, r: CreateRoom) -> AppResult<Room> {
    c.transaction(|c| {
        manageable_unit(c, who, unit)?;
        let row =
            Room { id: Uuid::new_v4(), unit_id: unit, name: r.name, room_type: r.room_type, area_sqm: r.area_sqm };
        diesel::insert_into(rooms::table).values(&row).execute(c)?;
        Ok(row)
    })
}

pub fn list_amenities(c: &mut PgConnection, who: &AuthUser) -> AppResult<Vec<Amenity>> {
    who.require(Permission::ViewProperties)?;
    Ok(amenities::table.order(amenities::name).select(Amenity::as_select()).load(c)?)
}

pub fn create_amenity(c: &mut PgConnection, who: &AuthUser, r: CreateAmenity) -> AppResult<Amenity> {
    who.require(Permission::ManageProperties)?;
    let row = Amenity { id: Uuid::new_v4(), name: r.name.trim().into() };
    diesel::insert_into(amenities::table).values(&row).execute(c)?;
    Ok(row)
}

pub fn set_property_amenities(
    c: &mut PgConnection,
    who: &AuthUser,
    id: Uuid,
    r: SetAmenities,
) -> AppResult<Vec<Amenity>> {
    c.transaction(|c| {
        manageable(c, who, id)?;
        diesel::delete(property_amenities::table.filter(property_amenities::property_id.eq(id))).execute(c)?;
        let mut ids = r.amenity_ids;
        ids.sort();
        ids.dedup();
        let rows: Vec<_> = ids
            .iter()
            .map(|a| (property_amenities::property_id.eq(id), property_amenities::amenity_id.eq(*a)))
            .collect();
        diesel::insert_into(property_amenities::table).values(rows).execute(c)?;
        portfolio::property_amenities_of(c, id)
    })
}

pub fn set_unit_amenities(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: SetAmenities) -> AppResult<Vec<Amenity>> {
    c.transaction(|c| {
        manageable_unit(c, who, id)?;
        diesel::delete(unit_amenities::table.filter(unit_amenities::unit_id.eq(id))).execute(c)?;
        let mut ids = r.amenity_ids;
        ids.sort();
        ids.dedup();
        let rows: Vec<_> =
            ids.iter().map(|a| (unit_amenities::unit_id.eq(id), unit_amenities::amenity_id.eq(*a))).collect();
        diesel::insert_into(unit_amenities::table).values(rows).execute(c)?;
        portfolio::unit_amenities_of(c, id)
    })
}
