//! Database queries. Everything goes through Diesel's parameterised query builder.
//! Services own transactions and business rules; list functions apply the caller's scope.
pub mod finance;
pub mod leasing;
pub mod operations;
pub mod portfolio;
pub mod system;

use uuid::Uuid;

/// Which properties a caller may see.
#[derive(Debug, Clone)]
pub enum Scope {
    All,
    Properties(Vec<Uuid>),
}

impl Scope {
    pub fn ids(&self) -> Option<Vec<Uuid>> {
        match self {
            Scope::All => None,
            Scope::Properties(ids) => Some(ids.clone()),
        }
    }
    pub fn contains(&self, id: Uuid) -> bool {
        match self {
            Scope::All => true,
            Scope::Properties(ids) => ids.contains(&id),
        }
    }
}

/// Counts and loads one page of a filtered query. `$build` is evaluated twice.
macro_rules! paginate {
    ($c:expr, $p:expr, $build:expr, $order:expr) => {{
        let total: i64 = $build().count().get_result($c)?;
        let data = $order($build()).limit($p.per_page()).offset($p.offset()).load($c)?;
        Ok(crate::dto::common::Page::new(data, total, $p))
    }};
}

/// Applies `.asc()` or `.desc()` plus a stable tie-breaker.
macro_rules! order_by {
    ($q:expr, $col:expr, $desc:expr, $tie:expr) => {
        if $desc {
            $q.order(($col.desc(), $tie.asc()))
        } else {
            $q.order(($col.asc(), $tie.asc()))
        }
    };
}

pub(crate) use {order_by, paginate};
