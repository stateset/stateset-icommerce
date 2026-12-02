//! Multi-threaded SQLite WAL inventory contention & audit-chain throughput smoke tests.
//!
//! Proves under real multi-thread contention against a file-backed SQLite database:
//!   1. 12 parallel threads racing to reserve 1 unit each against 5 available units
//!      yields EXACTLY 5 reservations, 7 clean rejections, and 0 remaining stock
//!      (zero oversell, zero negative balances, zero database corruption).
//!   2. Sustained governed kernel command burst (25 sequential commands) produces a
//!      25-entry cryptographic receipt chain verified offline via `KernelAudit::verify_bundle`.

use rust_decimal_macros::dec;
use stateset_core::{CreateInventoryItem, KernelPolicy};
use stateset_embedded::{Commerce, KernelAudit};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::Instant;
use uuid::Uuid;

#[test]
fn multithread_wal_inventory_reservation_never_oversells() {
    let dir = std::env::temp_dir().join(format!("stateset-conc-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let db_path = dir.join("contention.db");
    let db_str = db_path.to_string_lossy().to_string();

    {
        let seed = Commerce::new(&db_str).expect("open seed db");
        seed.inventory()
            .create_item(CreateInventoryItem {
                sku: "WAL-SCARCE-1".into(),
                name: "Contention Collector Item".into(),
                initial_quantity: Some(dec!(5)),
                ..Default::default()
            })
            .expect("create scarce item");
    }

    const THREADS: usize = 12;
    let barrier = Arc::new(Barrier::new(THREADS));
    let mut handles = Vec::with_capacity(THREADS);

    for idx in 0..THREADS {
        let path = db_str.clone();
        let b = Arc::clone(&barrier);
        handles.push(thread::spawn(move || {
            let commerce = Commerce::new(&path).expect("open thread db");
            b.wait();
            commerce
                .inventory()
                .reserve("WAL-SCARCE-1", dec!(1), "order", &format!("ord-conc-{idx}"), Some(300))
                .is_ok()
        }));
    }

    let successes =
        handles.into_iter().map(|h| h.join().expect("thread join")).filter(|ok| *ok).count();
    assert_eq!(successes, 5, "Exactly 5 of 12 racing threads must win the 5 available units");

    let check = Commerce::new(&db_str).expect("open verification db");
    let stock = check.inventory().get_stock("WAL-SCARCE-1").expect("get stock").unwrap();
    assert_eq!(stock.total_on_hand, dec!(5));
    assert_eq!(stock.total_allocated, dec!(5));
    assert_eq!(stock.total_available, dec!(0), "Available stock must never drop below zero");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn governed_audit_chain_burst_and_offline_verification_throughput() {
    let commerce = Commerce::new(":memory:").expect("open in-memory commerce");

    let policy: KernelPolicy = serde_json::from_value(serde_json::json!({
        "version": "perf-v1",
        "commands": {
            "customers.create": {
                "required_capabilities": ["customers.create"],
                "requires_approval": false,
                "requires_tenant": true,
                "requires_store": true,
                "allowed_tenant_ids": ["tenant:perf"],
                "allowed_store_ids": ["store:perf"],
                "requires_agent_delegation": true,
                "requires_signed_authority": false
            }
        }
    }))
    .expect("deserialize kernel policy");

    const COUNT: usize = 25;
    let started = Instant::now();
    for i in 0..COUNT {
        let cmd = serde_json::json!({
            "contract_version": "1.0",
            "command_id": Uuid::new_v4(),
            "idempotency_key": format!("perf-idem-{i}"),
            "command_type": "customers.create",
            "store_id": "store:perf",
            "principal": {
                "id": "agent:perf",
                "kind": "agent",
                "tenant_id": "tenant:perf",
                "delegated_by": "operator:perf",
                "capabilities": ["customers.create"]
            },
            "mode": "apply",
            "payload": {
                "email": format!("perf-{i}@example.com"),
                "first_name": "Perf",
                "last_name": format!("User{i}")
            },
            "issued_at": chrono::Utc::now()
        });
        let receipt =
            commerce.execute_kernel_command(cmd, policy.clone()).expect("execute kernel cmd");
        assert_eq!(receipt.get("status").and_then(|s| s.as_str()), Some("succeeded"));
    }
    let elapsed = started.elapsed();

    let audit = commerce.kernel_audit().expect("kernel audit");
    let live_verify = audit.verify_chain().expect("verify live chain");
    assert!(live_verify.valid);
    assert_eq!(live_verify.entries, COUNT as u64);

    let bundle = audit.export_bundle().expect("export audit bundle");
    let offline = KernelAudit::verify_bundle(&bundle).expect("offline verify");
    assert!(offline.valid);
    assert_eq!(offline.entries, COUNT as u64);
    assert!(
        elapsed.as_secs() < 30,
        "25 governed SQLite writes + receipts unexpectedly slow: {elapsed:?}"
    );
}
