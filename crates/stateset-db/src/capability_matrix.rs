//! Explicit SQLite vs. PostgreSQL backend capability matrix.
//!
//! StateSet iCommerce runs embedded on SQLite by default and supports
//! PostgreSQL for multi-worker deployments. Most commerce domains work
//! identically on both backends, while a small set of SQLite-specific
//! extensions (such as `sqlite-vec` vector search) are SQLite-only.
//!
//! Callers preparing to graduate from local SQLite to PostgreSQL can inspect
//! [`backend_capability_matrix`] or call [`check_postgres_migration_readiness`]
//! up front rather than discovering unsupported domains at runtime.

use serde::{Deserialize, Serialize};

/// Support level for a single domain on a given database backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackendSupport {
    /// Fully implemented and tested on this backend.
    Full,
    /// Requires an optional Cargo feature flag on this backend.
    FeatureGated,
    /// Not implemented on this backend.
    Unsupported,
}

/// Capability record describing one domain's backend parity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainBackendCapability {
    pub domain: &'static str,
    pub sqlite: BackendSupport,
    pub postgres: BackendSupport,
    pub notes: &'static str,
}

/// Result of checking whether a set of domains can move cleanly to PostgreSQL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PostgresMigrationReadiness {
    pub ready: bool,
    pub supported_domains: Vec<String>,
    pub unsupported_domains: Vec<String>,
    pub unknown_domains: Vec<String>,
}

const CAPABILITY_MATRIX: &[DomainBackendCapability] = &[
    DomainBackendCapability {
        domain: "customers",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "Full CRUD, addresses, and transactional audit facts",
    },
    DomainBackendCapability {
        domain: "products",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "Products, variants, and pricing",
    },
    DomainBackendCapability {
        domain: "inventory",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "Atomic oversell-proof reservations and adjustments",
    },
    DomainBackendCapability {
        domain: "carts",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "Carts, items, shipping, discounts, and idempotent checkout",
    },
    DomainBackendCapability {
        domain: "orders",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "Orders, line items, and guarded state transitions",
    },
    DomainBackendCapability {
        domain: "payments",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "Payments, captures, and over-refund-proof refunds",
    },
    DomainBackendCapability {
        domain: "returns",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "RMA lifecycle, tracking, and refund coordination",
    },
    DomainBackendCapability {
        domain: "shipments",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "Shipments, tracking, and carrier label events",
    },
    DomainBackendCapability {
        domain: "tax",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "Jurisdictions, rates, exemptions, and calculations",
    },
    DomainBackendCapability {
        domain: "promotions",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "Promotions, coupons, and redemption caps",
    },
    DomainBackendCapability {
        domain: "subscriptions",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "Plans, subscriptions, pauses, and billing cycles",
    },
    DomainBackendCapability {
        domain: "general_ledger",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "Chart of accounts, balanced journals, and trial balances",
    },
    DomainBackendCapability {
        domain: "accounts_payable",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "Vendor bills, payments, and AP aging",
    },
    DomainBackendCapability {
        domain: "accounts_receivable",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "AR statements, credit memos, and dunning",
    },
    DomainBackendCapability {
        domain: "invoices",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "Customer invoices and partial payments",
    },
    DomainBackendCapability {
        domain: "purchase_orders",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "Suppliers, POs, and receiving",
    },
    DomainBackendCapability {
        domain: "warehouse",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "Warehouses, bins, lots, serials, and fulfillment waves",
    },
    DomainBackendCapability {
        domain: "manufacturing",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "BOMs, work orders, and production batches",
    },
    DomainBackendCapability {
        domain: "gift_cards",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "Gift cards, balances, and redemptions",
    },
    DomainBackendCapability {
        domain: "store_credits",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "Store credit accounts and transactions",
    },
    DomainBackendCapability {
        domain: "loyalty",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "Programs, tiers, points, and rewards",
    },
    DomainBackendCapability {
        domain: "x402",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "x402 payment intents, nonce uniqueness, and settlements",
    },
    DomainBackendCapability {
        domain: "a2a",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "Agent cards, quotes, escrow, splits, and disputes",
    },
    DomainBackendCapability {
        domain: "kernel_governance",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Full,
        notes: "Governed command receipts, budgets, and outbox",
    },
    DomainBackendCapability {
        domain: "vector",
        sqlite: BackendSupport::FeatureGated,
        postgres: BackendSupport::Unsupported,
        notes: "Requires SQLite `vector` feature (sqlite-vec); use pgvector externally on Postgres",
    },
    DomainBackendCapability {
        domain: "local_sqlite_backup",
        sqlite: BackendSupport::Full,
        postgres: BackendSupport::Unsupported,
        notes: "SQLite file-image backup; use pg_dump or `portability` JSON export on Postgres",
    },
];

/// Return the authoritative backend capability matrix.
#[must_use]
pub const fn backend_capability_matrix() -> &'static [DomainBackendCapability] {
    CAPABILITY_MATRIX
}

/// Return all domains that are currently supported on SQLite but not PostgreSQL.
#[must_use]
pub fn sqlite_only_domains() -> Vec<&'static str> {
    CAPABILITY_MATRIX
        .iter()
        .filter(|entry| {
            entry.sqlite != BackendSupport::Unsupported
                && entry.postgres == BackendSupport::Unsupported
        })
        .map(|entry| entry.domain)
        .collect()
}

/// Return all domains supported on PostgreSQL.
#[must_use]
pub fn postgres_supported_domains() -> Vec<&'static str> {
    CAPABILITY_MATRIX
        .iter()
        .filter(|entry| entry.postgres != BackendSupport::Unsupported)
        .map(|entry| entry.domain)
        .collect()
}

/// Evaluate whether a workload using `required_domains` can migrate to PostgreSQL
/// without hitting unsupported backend gaps.
#[must_use]
pub fn check_postgres_migration_readiness(required_domains: &[&str]) -> PostgresMigrationReadiness {
    let mut supported_domains = Vec::new();
    let mut unsupported_domains = Vec::new();
    let mut unknown_domains = Vec::new();

    for domain in required_domains {
        match CAPABILITY_MATRIX.iter().find(|entry| entry.domain == *domain) {
            Some(entry) if entry.postgres != BackendSupport::Unsupported => {
                supported_domains.push((*domain).to_string());
            }
            Some(_) => {
                unsupported_domains.push((*domain).to_string());
            }
            None => {
                unknown_domains.push((*domain).to_string());
            }
        }
    }

    PostgresMigrationReadiness {
        ready: unsupported_domains.is_empty() && unknown_domains.is_empty(),
        supported_domains,
        unsupported_domains,
        unknown_domains,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_has_no_duplicate_domains() {
        let mut seen = std::collections::BTreeSet::new();
        for entry in backend_capability_matrix() {
            assert!(seen.insert(entry.domain), "duplicate domain in matrix: {}", entry.domain);
        }
    }

    #[test]
    fn core_commerce_domains_are_postgres_ready() {
        let report = check_postgres_migration_readiness(&[
            "customers",
            "products",
            "inventory",
            "carts",
            "orders",
            "payments",
            "general_ledger",
            "kernel_governance",
        ]);
        assert!(report.ready);
        assert!(report.unsupported_domains.is_empty());
        assert!(report.unknown_domains.is_empty());
    }

    #[test]
    fn sqlite_only_domains_are_flagged_honestly() {
        let only = sqlite_only_domains();
        assert!(only.contains(&"vector"));
        let report = check_postgres_migration_readiness(&["orders", "vector", "made_up_domain"]);
        assert!(!report.ready);
        assert_eq!(report.supported_domains, vec!["orders"]);
        assert_eq!(report.unsupported_domains, vec!["vector"]);
        assert_eq!(report.unknown_domains, vec!["made_up_domain"]);
    }
}
