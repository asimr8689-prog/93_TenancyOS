use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Admin,
    Owner,
    Manager,
    Finance,
    Coordinator,
    Technician,
    Tenant,
    Auditor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    ManageUsers,
    CreateProperties,
    ManageProperties,
    ViewProperties,
    ManageTenants,
    ViewTenants,
    ManageLeases,
    ViewLeases,
    ViewFinance,
    ManageFinance,
    PayOwnInvoices,
    CreateMaintenance,
    ViewMaintenance,
    ManageMaintenance,
    ProgressWorkOrders,
    ViewInspections,
    ManageInspections,
    ViewVendors,
    ManageVendors,
    ViewReports,
    ViewAudit,
    RunJobs,
}

impl Role {
    pub const ALL: [Role; 8] = [
        Role::Admin,
        Role::Owner,
        Role::Manager,
        Role::Finance,
        Role::Coordinator,
        Role::Technician,
        Role::Tenant,
        Role::Auditor,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Role::Admin => "admin",
            Role::Owner => "owner",
            Role::Manager => "manager",
            Role::Finance => "finance",
            Role::Coordinator => "coordinator",
            Role::Technician => "technician",
            Role::Tenant => "tenant",
            Role::Auditor => "auditor",
        }
    }

    pub fn parse(s: &str) -> Option<Role> {
        Role::ALL.into_iter().find(|r| r.as_str() == s)
    }

    /// The property assignment that grants this role access to a property.
    pub fn assignment(self) -> Option<&'static str> {
        match self {
            Role::Owner => Some("owner"),
            Role::Manager => Some("manager"),
            Role::Finance => Some("finance"),
            Role::Coordinator => Some("maintenance"),
            Role::Auditor => Some("auditor"),
            Role::Admin | Role::Technician | Role::Tenant => None,
        }
    }

    pub fn permissions(self) -> &'static [Permission] {
        use Permission::*;
        match self {
            Role::Admin => &[
                ManageUsers,
                CreateProperties,
                ManageProperties,
                ViewProperties,
                ManageTenants,
                ViewTenants,
                ManageLeases,
                ViewLeases,
                ViewFinance,
                ManageFinance,
                CreateMaintenance,
                ViewMaintenance,
                ManageMaintenance,
                ProgressWorkOrders,
                ViewInspections,
                ManageInspections,
                ViewVendors,
                ManageVendors,
                ViewReports,
                ViewAudit,
                RunJobs,
            ],
            Role::Owner => {
                &[ViewProperties, ViewTenants, ViewLeases, ViewFinance, ViewMaintenance, ViewInspections, ViewReports]
            }
            Role::Manager => &[
                ManageProperties,
                ViewProperties,
                ManageTenants,
                ViewTenants,
                ManageLeases,
                ViewLeases,
                ViewFinance,
                CreateMaintenance,
                ViewMaintenance,
                ManageMaintenance,
                ProgressWorkOrders,
                ViewInspections,
                ManageInspections,
                ViewVendors,
                ManageVendors,
                ViewReports,
                RunJobs,
            ],
            Role::Finance => &[ViewProperties, ViewTenants, ViewLeases, ViewFinance, ManageFinance, ViewReports],
            Role::Coordinator => &[
                ViewProperties,
                CreateMaintenance,
                ViewMaintenance,
                ManageMaintenance,
                ProgressWorkOrders,
                ViewInspections,
                ManageInspections,
                ViewVendors,
                ManageVendors,
                ViewReports,
            ],
            Role::Technician => &[ViewMaintenance, ProgressWorkOrders],
            Role::Tenant => {
                &[ViewLeases, ViewFinance, PayOwnInvoices, CreateMaintenance, ViewMaintenance, ViewInspections]
            }
            Role::Auditor => &[
                ViewProperties,
                ViewTenants,
                ViewLeases,
                ViewFinance,
                ViewMaintenance,
                ViewInspections,
                ViewVendors,
                ViewReports,
                ViewAudit,
            ],
        }
    }

    pub fn can(self, p: Permission) -> bool {
        self.permissions().contains(&p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Permission::*;

    #[test]
    fn read_only_roles_cannot_mutate() {
        let writes = [
            ManageUsers,
            CreateProperties,
            ManageProperties,
            ManageTenants,
            ManageLeases,
            ManageFinance,
            PayOwnInvoices,
            CreateMaintenance,
            ManageMaintenance,
            ProgressWorkOrders,
            ManageInspections,
            ManageVendors,
            RunJobs,
        ];
        for role in [Role::Owner, Role::Auditor] {
            assert!(writes.iter().all(|p| !role.can(*p)), "{role:?}");
        }
    }

    #[test]
    fn separation_of_duties() {
        assert!(Role::Finance.can(ManageFinance) && !Role::Finance.can(ManageLeases));
        assert!(Role::Manager.can(ManageLeases) && !Role::Manager.can(ManageFinance));
        assert!(!Role::Tenant.can(ViewTenants) && !Role::Technician.can(ViewFinance));
        assert!(Role::ALL.iter().all(|r| Role::parse(r.as_str()) == Some(*r)));
    }
}
