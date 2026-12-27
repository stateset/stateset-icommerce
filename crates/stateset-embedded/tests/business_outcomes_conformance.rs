//! Cross-interface business-outcome conformance runner (Rust ground truth).
//!
//! Consumes `bindings/test-vectors/business-outcomes-v1.json` — the exact same
//! specification executed by the Node, Python, and Governed MCP conformance
//! suites — and verifies that the embedded Rust engine satisfies every
//! transactional business invariant identically.

use chrono::{Duration, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde_json::{Value, json};
use stateset_core::{
    CreateGlPeriod, CreateJournalEntry, CreateJournalEntryLine, EconomicBudget, KernelPolicy,
    ShipmentLineInput,
};
use stateset_embedded::{
    Commerce, CommerceError, CreateCustomer, CreateInventoryItem, CreateOrder, CreateOrderItem,
    CreatePayment, CreateProduct, CreateRefund, KernelAudit, OrderStatus, PaymentMethodType,
    PaymentTransactionStatus, RefundStatus,
};
use std::path::PathBuf;
use std::str::FromStr;
use uuid::Uuid;

fn load_corpus() -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../bindings/test-vectors/business-outcomes-v1.json");
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
    let doc: Value = serde_json::from_str(&raw).expect("valid conformance JSON");
    assert_eq!(doc["version"], 1);
    doc
}

fn dec_str(s: &str) -> Decimal {
    Decimal::from_str(s).unwrap_or_else(|e| panic!("invalid decimal '{s}': {e}"))
}

#[test]
fn conformance_partial_fulfillment_split_lines() {
    let corpus = load_corpus();
    let sc = &corpus["scenarios"]["partial_fulfillment_split_lines"];
    let commerce = Commerce::in_memory().expect("in-memory commerce");

    let customer = commerce
        .customers()
        .create(CreateCustomer {
            email: "conf-split@example.com".into(),
            first_name: "Ada".into(),
            last_name: "Conformance".into(),
            ..Default::default()
        })
        .expect("customer");

    let initial_stock = Decimal::from(sc["initial_stock"].as_i64().unwrap());
    let mut order_items = Vec::new();
    for line in sc["lines"].as_array().unwrap() {
        let sku = line["sku"].as_str().unwrap();
        let name = line["name"].as_str().unwrap();
        let qty = line["quantity"].as_i64().unwrap() as i32;
        let price = dec_str(line["unit_price"].as_str().unwrap());
        let prod = commerce
            .products()
            .create(CreateProduct { name: name.into(), ..Default::default() })
            .expect("product");
        commerce
            .inventory()
            .create_item(CreateInventoryItem {
                sku: sku.into(),
                name: name.into(),
                initial_quantity: Some(initial_stock),
                ..Default::default()
            })
            .expect("inventory");
        order_items.push(CreateOrderItem {
            product_id: prod.id,
            sku: sku.into(),
            name: name.into(),
            quantity: qty,
            unit_price: price,
            ..Default::default()
        });
    }

    let order = commerce
        .orders()
        .create(CreateOrder { customer_id: customer.id, items: order_items, ..Default::default() })
        .expect("create order");
    let sku_a = sc["lines"][0]["sku"].as_str().unwrap();
    let sku_b = sc["lines"][1]["sku"].as_str().unwrap();
    let item_a = order.items.iter().find(|i| i.sku == sku_a).unwrap().id;
    let item_b = order.items.iter().find(|i| i.sku == sku_b).unwrap().id;

    // First shipment: ONLY Product A
    let first = &sc["first_shipment"];
    let after_first = commerce
        .orders()
        .ship_lines(
            order.id,
            Some(first["tracking_number"].as_str().unwrap()),
            Some(vec![ShipmentLineInput {
                order_item_id: item_a,
                quantity: first["quantity"].as_i64().unwrap() as i32,
            }]),
        )
        .expect("first partial ship");
    assert_eq!(after_first.status, OrderStatus::PartiallyShipped);
    assert_eq!(
        after_first.items.iter().find(|i| i.id == item_a).unwrap().shipped_quantity,
        first["expected_shipped_a"].as_i64().unwrap() as i32
    );
    assert_eq!(
        after_first.items.iter().find(|i| i.id == item_b).unwrap().shipped_quantity,
        first["expected_shipped_b"].as_i64().unwrap() as i32
    );
    let stock_a_1 = commerce.inventory().get_stock(sku_a).expect("stock a").unwrap();
    let stock_b_1 = commerce.inventory().get_stock(sku_b).expect("stock b").unwrap();
    assert_eq!(stock_a_1.total_on_hand, dec_str(first["expected_on_hand_a"].as_str().unwrap()));
    assert_eq!(stock_b_1.total_on_hand, dec_str(first["expected_on_hand_b"].as_str().unwrap()));
    assert_eq!(stock_b_1.total_allocated, dec_str(first["expected_allocated_b"].as_str().unwrap()));

    // Second shipment: Product B completes order
    let second = &sc["second_shipment"];
    let after_second = commerce
        .orders()
        .ship_lines(
            order.id,
            Some(second["tracking_number"].as_str().unwrap()),
            Some(vec![ShipmentLineInput {
                order_item_id: item_b,
                quantity: second["quantity"].as_i64().unwrap() as i32,
            }]),
        )
        .expect("second ship");
    assert_eq!(after_second.status, OrderStatus::Shipped);
    assert_eq!(
        after_second.items.iter().find(|i| i.id == item_a).unwrap().shipped_quantity,
        second["expected_shipped_a"].as_i64().unwrap() as i32
    );
    assert_eq!(
        after_second.items.iter().find(|i| i.id == item_b).unwrap().shipped_quantity,
        second["expected_shipped_b"].as_i64().unwrap() as i32
    );
    let stock_a_2 = commerce.inventory().get_stock(sku_a).expect("stock a").unwrap();
    let stock_b_2 = commerce.inventory().get_stock(sku_b).expect("stock b").unwrap();
    assert_eq!(stock_a_2.total_on_hand, dec_str(second["expected_on_hand_a"].as_str().unwrap()));
    assert_eq!(stock_b_2.total_on_hand, dec_str(second["expected_on_hand_b"].as_str().unwrap()));
    assert_eq!(
        stock_a_2.total_allocated,
        dec_str(second["expected_allocated_a"].as_str().unwrap())
    );
    assert_eq!(
        stock_b_2.total_allocated,
        dec_str(second["expected_allocated_b"].as_str().unwrap())
    );
}

#[test]
fn conformance_atomic_overship_rejection_zero_drift() {
    let corpus = load_corpus();
    let sc = &corpus["scenarios"]["atomic_overship_rejection_zero_drift"];
    let commerce = Commerce::in_memory().expect("in-memory commerce");

    let customer = commerce
        .customers()
        .create(CreateCustomer {
            email: "conf-atom@example.com".into(),
            first_name: "Grace".into(),
            last_name: "Conformance".into(),
            ..Default::default()
        })
        .expect("customer");
    let sku = sc["line"]["sku"].as_str().unwrap();
    let name = sc["line"]["name"].as_str().unwrap();
    let prod = commerce
        .products()
        .create(CreateProduct { name: name.into(), ..Default::default() })
        .expect("product");
    commerce
        .inventory()
        .create_item(CreateInventoryItem {
            sku: sku.into(),
            name: name.into(),
            initial_quantity: Some(Decimal::from(sc["initial_stock"].as_i64().unwrap())),
            ..Default::default()
        })
        .expect("inventory");

    let order = commerce
        .orders()
        .create(CreateOrder {
            customer_id: customer.id,
            items: vec![CreateOrderItem {
                product_id: prod.id,
                sku: sku.into(),
                name: name.into(),
                quantity: sc["line"]["quantity"].as_i64().unwrap() as i32,
                unit_price: dec_str(sc["line"]["unit_price"].as_str().unwrap()),
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("create order");
    let outbox_before = commerce
        .database()
        .kernel_outbox_repo()
        .expect("outbox repo")
        .pending(1000)
        .expect("pending")
        .len();

    let err = commerce
        .orders()
        .ship_lines(
            order.id,
            Some("CONF-OVERSHIP"),
            Some(vec![ShipmentLineInput {
                order_item_id: order.items[0].id,
                quantity: sc["attempt_ship_quantity"].as_i64().unwrap() as i32,
            }]),
        )
        .expect_err("over-shipment must fail");
    assert!(matches!(err, CommerceError::ShipmentExceedsOrdered { .. }), "{err:?}");

    let after = commerce.orders().get(order.id).expect("get").expect("exists");
    let outbox_after = commerce
        .database()
        .kernel_outbox_repo()
        .expect("outbox repo")
        .pending(1000)
        .expect("pending")
        .len();
    let stock = commerce.inventory().get_stock(sku).expect("stock").unwrap();

    assert_eq!(after.status, OrderStatus::Pending);
    assert_eq!(after.version, sc["expected_version_after_rejection"].as_i64().unwrap() as i32);
    assert_eq!(
        after.items[0].shipped_quantity,
        sc["expected_shipped_after_rejection"].as_i64().unwrap() as i32
    );
    assert_eq!(
        stock.total_on_hand,
        dec_str(sc["expected_on_hand_after_rejection"].as_str().unwrap())
    );
    assert_eq!(
        stock.total_allocated,
        dec_str(sc["expected_allocated_after_rejection"].as_str().unwrap())
    );
    assert_eq!(
        outbox_after - outbox_before,
        sc["expected_outbox_delta"].as_u64().unwrap() as usize
    );
}

#[test]
fn conformance_omitted_amount_refund_replay_and_conflict() {
    let corpus = load_corpus();
    let sc = &corpus["scenarios"]["omitted_amount_refund_replay_and_conflict"];
    let commerce = Commerce::in_memory().expect("in-memory commerce");

    let pay_amount = dec_str(sc["payment_amount"].as_str().unwrap());
    let refund_amount = dec_str(sc["initial_refund_amount"].as_str().unwrap());
    let conflict_amount = dec_str(sc["conflicting_refund_amount"].as_str().unwrap());
    let reason = sc["reason"].as_str().unwrap().to_string();
    let key = sc["idempotency_key"].as_str().unwrap().to_string();

    let payment = commerce
        .payments()
        .create(CreatePayment {
            payment_method: PaymentMethodType::CreditCard,
            amount: pay_amount,
            ..Default::default()
        })
        .expect("create payment");
    commerce.payments().mark_completed(payment.id).expect("complete payment");

    let refund = commerce
        .payments()
        .create_refund(CreateRefund {
            payment_id: payment.id,
            amount: Some(refund_amount),
            reason: Some(reason.clone()),
            idempotency_key: Some(key.clone()),
            ..Default::default()
        })
        .expect("initial refund");
    let settled = commerce.payments().complete_refund(refund.id).expect("complete refund");
    assert_eq!(settled.status, RefundStatus::Completed);

    // Replay with omitted amount (None) + same key -> exact same refund ID
    let replayed_omitted = commerce
        .payments()
        .create_refund(CreateRefund {
            payment_id: payment.id,
            amount: None,
            reason: Some(reason.clone()),
            idempotency_key: Some(key.clone()),
            ..Default::default()
        })
        .expect("omitted-amount replay must succeed");
    assert_eq!(replayed_omitted.id, refund.id);
    assert_eq!(replayed_omitted.status, RefundStatus::Completed);

    // Replay with explicit matching amount + same key -> exact same refund ID
    let replayed_explicit = commerce
        .payments()
        .create_refund(CreateRefund {
            payment_id: payment.id,
            amount: Some(refund_amount),
            reason: Some(reason.clone()),
            idempotency_key: Some(key.clone()),
            ..Default::default()
        })
        .expect("explicit matching replay must succeed");
    assert_eq!(replayed_explicit.id, refund.id);

    // Conflicting explicit amount + same key -> rejected with Conflict
    let err = commerce
        .payments()
        .create_refund(CreateRefund {
            payment_id: payment.id,
            amount: Some(conflict_amount),
            reason: Some(reason),
            idempotency_key: Some(key),
            ..Default::default()
        })
        .expect_err("conflicting refund amount must fail");
    assert!(matches!(err, CommerceError::Conflict(_)), "{err:?}");

    let reloaded = commerce.payments().get(payment.id).expect("get").expect("exists");
    let refunds = commerce.payments().get_refunds(payment.id).expect("refunds");
    assert_eq!(refunds.len(), sc["expected_refund_count"].as_u64().unwrap() as usize);
    assert_eq!(reloaded.amount_refunded, dec_str(sc["expected_amount_refunded"].as_str().unwrap()));
    assert_eq!(reloaded.status, PaymentTransactionStatus::Refunded);
}

#[test]
fn conformance_verifiable_order_to_cash_with_gl_and_offline_audit() {
    let corpus = load_corpus();
    let sc = &corpus["scenarios"]["verifiable_order_to_cash_with_gl_and_offline_audit"];
    let commerce = Commerce::in_memory().expect("in-memory commerce");

    let tenant_id = sc["tenant_id"].as_str().unwrap();
    let store_id = sc["store_id"].as_str().unwrap();
    let policy_version = sc["policy_version"].as_str().unwrap();
    let payment_amount = sc["payment_amount"].as_str().unwrap();
    let refund_amount = sc["refund_amount"].as_str().unwrap();
    let net_revenue = dec_str(sc["net_revenue"].as_str().unwrap());

    let caps = [
        "customers.create",
        "payments.create",
        "payments.complete",
        "payments.create_refund",
        "payments.complete_refund",
    ];
    let mut commands_map = serde_json::Map::new();
    for cap in caps {
        commands_map.insert(
            cap.to_string(),
            json!({
                "required_capabilities": [cap],
                "requires_approval": false,
                "requires_tenant": true,
                "requires_store": true,
                "allowed_tenant_ids": [tenant_id],
                "allowed_store_ids": [store_id],
                "requires_agent_delegation": true,
                "requires_signed_authority": false
            }),
        );
    }
    let policy: KernelPolicy = serde_json::from_value(json!({
        "version": policy_version,
        "trusted_authority_keys": {},
        "commands": commands_map
    }))
    .expect("policy");

    let now = Utc::now();
    let budget: EconomicBudget = serde_json::from_value(json!({
        "budget_id": "budget:conformance-rust",
        "principal_id": "agent:conformance",
        "tenant_id": tenant_id,
        "store_id": store_id,
        "limit": { "amount": sc["budget_limit"].as_str().unwrap(), "currency": "USD" },
        "valid_from": (now - Duration::minutes(1)).to_rfc3339(),
        "expires_at": (now + Duration::days(7)).to_rfc3339()
    }))
    .expect("budget");
    commerce.provision_economic_budget(&budget).expect("provision budget");

    let run = |cmd_type: &str, payload: Value, commitment: Option<Value>| -> Value {
        let mut env = json!({
            "contract_version": "1.0",
            "command_id": Uuid::new_v4().to_string(),
            "idempotency_key": Uuid::new_v4().to_string(),
            "command_type": cmd_type,
            "store_id": store_id,
            "policy_version": policy_version,
            "principal": {
                "id": "agent:conformance",
                "kind": "agent",
                "tenant_id": tenant_id,
                "delegated_by": "operator:conformance",
                "capabilities": caps
            },
            "payload": payload,
            "mode": "apply",
            "issued_at": Utc::now().to_rfc3339()
        });
        if let Some(c) = commitment {
            env["commitment"] = c;
        }
        commerce.execute_kernel_command(env, policy.clone()).expect("execute kernel command")
    };

    let cust = run(
        "customers.create",
        json!({ "email": "otc-rust@example.com", "first_name": "Ada", "last_name": "OTC" }),
        None,
    );
    assert_eq!(cust["status"], "succeeded");
    let customer_id = cust["result"]["id"].as_str().unwrap();

    let pay = run(
        "payments.create",
        json!({
            "customer_id": customer_id,
            "amount": payment_amount,
            "currency": "USD",
            "payment_method": "credit_card"
        }),
        Some(json!({
            "budget_id": "budget:conformance-rust",
            "amount": { "amount": payment_amount, "currency": "USD" }
        })),
    );
    assert_eq!(pay["status"], "succeeded");
    let payment_id_str = pay["result"]["id"].as_str().unwrap();

    let cap = run("payments.complete", json!({ "payment_id": payment_id_str }), None);
    assert_eq!(cap["status"], "succeeded");

    let ref_create = run(
        "payments.create_refund",
        json!({
            "payment_id": payment_id_str,
            "amount": refund_amount,
            "reason": "Partial return"
        }),
        Some(json!({
            "budget_id": "budget:conformance-rust",
            "amount": { "amount": refund_amount, "currency": "USD" }
        })),
    );
    assert_eq!(ref_create["status"], "succeeded");
    let refund_id_str = ref_create["result"]["id"].as_str().unwrap();

    let ref_done = run("payments.complete_refund", json!({ "refund_id": refund_id_str }), None);
    assert_eq!(ref_done["status"], "succeeded");

    let payment_id = Uuid::parse_str(payment_id_str).unwrap().into();
    let payment_after = commerce.payments().get(payment_id).expect("get").expect("exists");
    assert_eq!(
        payment_after.amount_refunded,
        dec_str(sc["expected_net_refunded"].as_str().unwrap())
    );

    // Balanced double-entry GL posting for net settled revenue ($100.00)
    let accounts = commerce.general_ledger().initialize_chart_of_accounts().expect("coa");
    let cash_id = accounts
        .iter()
        .find(|a| a.account_number == sc["gl_accounts"]["cash"].as_str().unwrap())
        .unwrap()
        .id;
    let rev_id = accounts
        .iter()
        .find(|a| a.account_number == sc["gl_accounts"]["revenue"].as_str().unwrap())
        .unwrap()
        .id;
    let period = commerce
        .general_ledger()
        .create_period(CreateGlPeriod {
            period_name: "FY2026-Conformance".into(),
            fiscal_year: 2026,
            period_number: 1,
            start_date: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            end_date: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
        })
        .expect("period");
    commerce.general_ledger().open_period(period.id).expect("open period");

    let je = commerce
        .general_ledger()
        .create_journal_entry(CreateJournalEntry {
            entry_date: NaiveDate::from_ymd_opt(2026, 12, 15).unwrap(),
            entry_type: None,
            description: "Net settled revenue (order-to-cash conformance)".into(),
            lines: vec![
                CreateJournalEntryLine::debit(cash_id, net_revenue, Some("Cash settled".into())),
                CreateJournalEntryLine::credit(rev_id, net_revenue, Some("Net sales".into())),
            ],
            source_document_type: None,
            source_document_id: None,
            auto_post: Some(true),
            fx: None,
        })
        .expect("journal entry");
    assert_eq!(je.total_debits, net_revenue);
    assert_eq!(je.total_credits, net_revenue);

    let tb = commerce
        .general_ledger()
        .get_trial_balance(NaiveDate::from_ymd_opt(2026, 12, 31).unwrap())
        .expect("trial balance");
    assert_eq!(tb.is_balanced, sc["expected_trial_balance_balanced"].as_bool().unwrap());
    assert_eq!(tb.total_debits, tb.total_credits);
    assert_eq!(tb.total_debits, net_revenue);

    // Export audit bundle, drop DB handle, verify offline, and prove 1-cent tamper detection
    let bundle = commerce.kernel_audit().expect("audit").export_bundle().expect("export bundle");
    drop(commerce);
    assert!(
        bundle.entries.len() >= sc["expected_minimum_audit_entries"].as_u64().unwrap() as usize
    );
    let verified = KernelAudit::verify_bundle(&bundle).expect("verify offline");
    assert!(verified.valid);

    let mut tampered = bundle;
    let pay_entry = tampered
        .entries
        .iter_mut()
        .find(|e| e.receipt["command_type"] == "payments.create")
        .expect("payments.create entry");
    pay_entry.receipt["result"]["amount"] = json!(sc["tampered_amount"].as_str().unwrap());
    let tampered_check = KernelAudit::verify_bundle(&tampered).expect("verify tampered");
    assert!(!tampered_check.valid, "1-cent tamper must invalidate offline audit bundle");
}
