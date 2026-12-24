#![cfg(feature = "postgres")]

//! Live PostgreSQL parity tests for Wave 1E–1F governed Trust Kernel commands.
//!
//! Exercises the real wire JSON dispatcher (`PostgresDatabase::execute_kernel_command_async`)
//! against live PostgreSQL transactions, proving preview isolation, idempotency replay,
//! operator-owned tenant binding, cross-tenant refusal, and intact SHA-256 audit chains
//! across X402, A2A credit terms, agent cards, A2A purchase delivery, Warehouse, Lots,
//! Serials, and Fulfillment.
//!
//! Requires a live PostgreSQL instance (`POSTGRES_URL` / `DATABASE_URL`); skipped otherwise.

use chrono::Utc;
use rust_decimal_macros::dec;
use serde_json::{Value, json};
use stateset_core::{
    A2ASkill, CreateA2APurchase, CreateAgentCard, CreateCustomer, CreateInventoryItem, CreateOrder,
    CreateOrderItem, CreateShipment, CreateX402PaymentIntent, CurrencyCode, ExecutionMode,
    ItemAvailability, KernelCommandPolicy, KernelPolicy, KernelPrincipal, PrincipalKind, ProductId,
    QuotedItem, X402Asset, X402Network,
};
use stateset_db::PostgresDatabase;
use uuid::Uuid;

fn postgres_url() -> Option<String> {
    stateset_test_utils::postgres_url()
}

fn policy_for(commands: &[&str]) -> KernelPolicy {
    let mut policy = KernelPolicy::new("pg-wave1-policy");
    for &cmd in commands {
        policy = policy.allow(cmd, KernelCommandPolicy::requiring([cmd]));
    }
    policy
}

fn envelope(
    command_type: &str,
    tenant_id: &str,
    mode: ExecutionMode,
    idempotency_key: String,
    payload: Value,
) -> Value {
    json!({
        "contract_version": "1.0",
        "command_id": Uuid::new_v4(),
        "idempotency_key": idempotency_key,
        "command_type": command_type,
        "principal": KernelPrincipal {
            id: "agent:pg-wave1".into(),
            kind: PrincipalKind::Agent,
            tenant_id: Some(tenant_id.into()),
            delegated_by: Some("operator:pg".into()),
            capabilities: vec![command_type.into()],
        },
        "store_id": "store:pg-wave1",
        "correlation_id": null,
        "causation_id": null,
        "expected_version": null,
        "policy_version": "pg-wave1-policy",
        "approval": null,
        "authority": null,
        "deadline": null,
        "trace_id": null,
        "mode": mode,
        "payload": payload,
        "issued_at": Utc::now(),
    })
}

async fn apply_ok(
    db: &PostgresDatabase,
    policy: &KernelPolicy,
    tenant_id: &str,
    command_type: &str,
    payload: Value,
) -> Value {
    let key = format!("pg-wave1-{command_type}-{}", Uuid::new_v4());
    let receipt = db
        .execute_kernel_command_async(
            envelope(command_type, tenant_id, ExecutionMode::Apply, key, payload),
            policy.clone(),
        )
        .await
        .unwrap_or_else(|e| panic!("{command_type} errored: {e}"));
    assert_eq!(receipt["status"], "succeeded", "{command_type} did not succeed: {receipt}");
    receipt
}

#[tokio::test]
async fn postgres_kernel_wave1f_x402_a2a_agent_cards_and_delivery() {
    let Some(url) = postgres_url() else {
        eprintln!("POSTGRES_URL or DATABASE_URL not set; skipping Wave 1F Postgres parity test");
        return;
    };
    let db = PostgresDatabase::connect(&url).await.expect("connect and migrate postgres");
    let tag = Uuid::new_v4().simple().to_string();
    let tenant = format!("tenant:pg-1f-{tag}");
    let other_tenant = format!("tenant:pg-other-{tag}");

    let commands = [
        "x402.intent.cancel",
        "a2a.credit_terms.create",
        "a2a.credit_terms.charge",
        "a2a.credit_terms.payment.record",
        "agent_cards.update",
        "agent_cards.suspend",
        "agent_cards.reactivate",
        "a2a.purchase.status.update",
        "a2a.purchase.confirm_delivery",
    ];
    let policy = policy_for(&commands);

    // 1. x402.intent.cancel — prove preview does NOT cancel, apply cancels, and replay returns same receipt
    let intent = db
        .x402_payment_intents()
        .create_async(CreateX402PaymentIntent {
            payer_address: format!("0x1111{tag}"),
            payee_address: format!("0x2222{tag}"),
            amount: 5_000_000,
            asset: X402Asset::Usdc,
            network: X402Network::SetChain,
            ..Default::default()
        })
        .await
        .expect("seed x402 intent");

    let preview_cancel = db
        .execute_kernel_command_async(
            envelope(
                "x402.intent.cancel",
                &tenant,
                ExecutionMode::Preview,
                format!("preview-cancel-{tag}"),
                json!({ "intent_id": intent.id }),
            ),
            policy.clone(),
        )
        .await
        .expect("preview cancel");
    assert_eq!(preview_cancel["status"], "previewed");
    let still_created = db
        .x402_payment_intents()
        .get_async(intent.id)
        .await
        .expect("get intent")
        .expect("intent exists");
    assert_eq!(still_created.status.to_string(), "created");

    let cancel_key = format!("apply-cancel-{tag}");
    let first_cancel = db
        .execute_kernel_command_async(
            envelope(
                "x402.intent.cancel",
                &tenant,
                ExecutionMode::Apply,
                cancel_key.clone(),
                json!({ "intent_id": intent.id }),
            ),
            policy.clone(),
        )
        .await
        .expect("apply cancel");
    assert_eq!(first_cancel["status"], "succeeded");
    assert_eq!(first_cancel["result"]["status"], "cancelled");

    let replay_cancel = db
        .execute_kernel_command_async(
            envelope(
                "x402.intent.cancel",
                &tenant,
                ExecutionMode::Apply,
                cancel_key,
                json!({ "intent_id": intent.id }),
            ),
            policy.clone(),
        )
        .await
        .expect("replay cancel");
    assert_eq!(replay_cancel["receipt_id"], first_cancel["receipt_id"]);
    assert_eq!(replay_cancel["audit_hash"], first_cancel["audit_hash"]);

    // 2. Agent cards: update, suspend, reactivate
    let buyer = db
        .agent_cards()
        .create_async(CreateAgentCard {
            name: format!("PG Buyer {tag}"),
            wallet_address: format!("0xbuy{tag}"),
            public_key: format!("0x{}", "aa".repeat(32)),
            supported_networks: Some(vec![X402Network::SetChain]),
            supported_assets: Some(vec![X402Asset::Usdc]),
            a2a_skills: Some(vec![A2ASkill::Buy]),
            ..Default::default()
        })
        .await
        .expect("create buyer card");
    let seller = db
        .agent_cards()
        .create_async(CreateAgentCard {
            name: format!("PG Seller {tag}"),
            wallet_address: format!("0xsell{tag}"),
            public_key: format!("0x{}", "bb".repeat(32)),
            supported_networks: Some(vec![X402Network::SetChain]),
            supported_assets: Some(vec![X402Asset::Usdc]),
            a2a_skills: Some(vec![A2ASkill::Sell]),
            ..Default::default()
        })
        .await
        .expect("create seller card");

    let updated = apply_ok(
        &db,
        &policy,
        &tenant,
        "agent_cards.update",
        json!({
            "agent_id": seller.id,
            "changes": {
                "name": format!("PG Seller Pro {tag}"),
                "description": "Postgres verified supplier",
                "a2a_skills": ["sell", "quote", "fulfill"],
                "max_transaction_amount": 100000000
            }
        }),
    )
    .await;
    assert_eq!(updated["result"]["description"], "Postgres verified supplier");
    assert_eq!(updated["result"]["a2a_skills"], json!(["sell", "quote", "fulfill"]));

    let suspended = apply_ok(
        &db,
        &policy,
        &tenant,
        "agent_cards.suspend",
        json!({ "agent_id": seller.id, "reason": "Compliance check" }),
    )
    .await;
    assert_eq!(suspended["result"]["active"], false);
    assert_eq!(suspended["result"]["suspension_reason"], "Compliance check");

    let reactivated =
        apply_ok(&db, &policy, &tenant, "agent_cards.reactivate", json!({ "agent_id": seller.id }))
            .await;
    assert_eq!(reactivated["result"]["active"], true);
    assert!(reactivated["result"]["suspension_reason"].is_null());

    // 3. A2A bilateral credit terms: tenant derived strictly from principal.tenant_id
    let terms_receipt = apply_ok(
        &db,
        &policy,
        &tenant,
        "a2a.credit_terms.create",
        json!({
            "creditor_agent_id": seller.id.to_string(),
            "debtor_agent_id": buyer.id.to_string(),
            "credit_limit": "500.00",
            "currency": "USD",
            "payment_terms": "net_30",
            "min_trust_tier": "standard"
        }),
    )
    .await;
    let terms_id: Uuid = serde_json::from_value(terms_receipt["result"]["id"].clone())
        .expect("parse credit terms uuid");
    assert_eq!(terms_receipt["result"]["tenant_id"], tenant);

    let charge_receipt = apply_ok(
        &db,
        &policy,
        &tenant,
        "a2a.credit_terms.charge",
        json!({
            "terms_id": terms_id,
            "amount": "125.50",
            "reference_id": "PG-INV-1",
            "notes": "Initial draw"
        }),
    )
    .await;
    assert_eq!(charge_receipt["result"]["entry"]["entry_type"], "charge");
    assert_eq!(charge_receipt["result"]["terms"]["outstanding_balance"], "125.50");

    // Cross-tenant charge must be rejected without mutating the line
    let cross_tenant_charge = db
        .execute_kernel_command_async(
            envelope(
                "a2a.credit_terms.charge",
                &other_tenant,
                ExecutionMode::Apply,
                format!("xtenant-charge-{tag}"),
                json!({ "terms_id": terms_id, "amount": "10.00" }),
            ),
            policy.clone(),
        )
        .await
        .expect("cross-tenant charge returns rejection receipt");
    assert_eq!(cross_tenant_charge["status"], "rejected");

    let pay_receipt = apply_ok(
        &db,
        &policy,
        &tenant,
        "a2a.credit_terms.payment.record",
        json!({
            "terms_id": terms_id,
            "amount": "25.50",
            "reference_id": "PG-PAY-1",
            "notes": "Partial repayment"
        }),
    )
    .await;
    assert_eq!(pay_receipt["result"]["entry"]["entry_type"], "payment");
    assert_eq!(pay_receipt["result"]["terms"]["outstanding_balance"], "100.00");

    let entries = db
        .a2a_credit_terms()
        .list_entries_async(&tenant, terms_id)
        .await
        .expect("list credit entries");
    assert_eq!(entries.len(), 2);

    // 4. A2A purchase status transitions & one-shot delivery confirmation
    let purchase = db
        .a2a_purchases()
        .create_purchase_async(CreateA2APurchase {
            buyer_agent_id: buyer.id,
            seller_agent_id: seller.id,
            quote_id: None,
            payment_intent_id: None,
            items: vec![QuotedItem {
                line_number: 1,
                sku: Some(format!("PG-A2A-{tag}")),
                name: "PG A2A Widget".into(),
                quantity: 2,
                unit_price: dec!(50.00),
                total: dec!(100.00),
                availability: ItemAvailability::InStock,
                lead_time_days: None,
            }],
            total: dec!(100.00),
            currency: Some(CurrencyCode::USD),
            fulfillment_type: None,
            notes: None,
            metadata: None,
        })
        .await
        .expect("seed a2a purchase");

    for next_status in ["payment_pending", "paid", "shipped"] {
        let step = apply_ok(
            &db,
            &policy,
            &tenant,
            "a2a.purchase.status.update",
            json!({ "purchase_id": purchase.id, "status": next_status }),
        )
        .await;
        assert_eq!(step["result"]["status"], next_status);
    }

    // Invalid rating (6) must reject cleanly without completing delivery
    let bad_rating = db
        .execute_kernel_command_async(
            envelope(
                "a2a.purchase.confirm_delivery",
                &tenant,
                ExecutionMode::Apply,
                format!("bad-rating-{tag}"),
                json!({
                    "purchase_id": purchase.id,
                    "signature": "sig-pg-bad",
                    "rating": 6
                }),
            ),
            policy.clone(),
        )
        .await
        .expect("bad rating returns rejection receipt");
    assert_eq!(bad_rating["status"], "rejected");

    let confirmed = apply_ok(
        &db,
        &policy,
        &tenant,
        "a2a.purchase.confirm_delivery",
        json!({
            "purchase_id": purchase.id,
            "signature": "sig-pg-delivery-001",
            "rating": 5,
            "feedback": "Verified on live PostgreSQL"
        }),
    )
    .await;
    assert_eq!(confirmed["result"]["status"], "completed");
    assert_eq!(confirmed["result"]["buyer_rating"], 5);
    assert_eq!(confirmed["result"]["buyer_feedback"], "Verified on live PostgreSQL");

    assert!(db.kernel_outbox().verify_audit_chain_async().await.expect("verify chain").valid);
}

#[tokio::test]
async fn postgres_kernel_wave1e_warehouse_lots_serials_and_fulfillment() {
    let Some(url) = postgres_url() else {
        eprintln!("POSTGRES_URL or DATABASE_URL not set; skipping Wave 1E Postgres parity test");
        return;
    };
    let db = PostgresDatabase::connect(&url).await.expect("connect and migrate postgres");
    let tag = Uuid::new_v4().simple().to_string();
    let short = &tag[..8];
    let tenant = format!("tenant:pg-1e-{short}");

    let commands = [
        "warehouse.create",
        "warehouse.update",
        "warehouse.zone.create",
        "warehouse.zone.update",
        "warehouse.location.create",
        "warehouse.bin.create",
        "warehouse.bin.adjust_level",
        "warehouse.inventory.adjust",
        "lots.create",
        "lots.update",
        "lots.adjust",
        "lots.reserve",
        "lots.reservation.release",
        "lots.split",
        "lots.certificate.add",
        "serials.create",
        "serials.update",
        "serials.reserve",
        "serials.reservation.confirm",
        "serials.move",
        "serials.sell",
        "serials.ownership.transfer",
        "serials.lot.quarantine",
        "serials.lot.release_quarantine",
        "serials.scrap",
        "fulfillment.pick.create",
        "fulfillment.pick.assign",
        "fulfillment.pick.start",
        "fulfillment.pick.complete",
        "fulfillment.pick.report_short",
        "fulfillment.pack.create",
        "fulfillment.pack.assign",
        "fulfillment.pack.start",
        "fulfillment.carton.add",
        "fulfillment.carton.item.add",
        "fulfillment.carton.mark_label_printed",
        "fulfillment.pack.complete",
        "fulfillment.ship.create",
        "fulfillment.ship.assign",
        "fulfillment.ship.print_label",
        "fulfillment.ship.complete",
    ];
    let policy = policy_for(&commands);
    let sku = format!("PG-SKU-{short}");

    // Seed inventory item, customer, order, and shipment for WMS / Fulfillment commands
    db.inventory()
        .create_item_async(CreateInventoryItem {
            sku: sku.clone(),
            name: format!("PG Item {short}"),
            initial_quantity: Some(dec!(100)),
            ..Default::default()
        })
        .await
        .expect("create inventory item");
    let customer = db
        .customers()
        .create_async(CreateCustomer {
            email: format!("pg-wave1e-{short}@example.invalid"),
            first_name: "PG".into(),
            last_name: "Tester".into(),
            ..Default::default()
        })
        .await
        .expect("create customer");
    let order = db
        .orders()
        .create_async(CreateOrder {
            customer_id: customer.id,
            currency: Some(CurrencyCode::USD),
            items: vec![CreateOrderItem {
                product_id: ProductId::new(),
                sku: sku.clone(),
                name: format!("PG Item {short}"),
                quantity: 3,
                unit_price: dec!(25.00),
                ..Default::default()
            }],
            ..Default::default()
        })
        .await
        .expect("create order");
    let shipment = db
        .shipments()
        .create_async(CreateShipment {
            order_id: order.id,
            recipient_name: "PG Buyer".into(),
            shipping_address: "100 Postgres Ave, Reno, NV 89501".into(),
            ..Default::default()
        })
        .await
        .expect("create shipment");

    // 1. Warehouse + Zone + Location + Bin
    let wh = apply_ok(
        &db,
        &policy,
        &tenant,
        "warehouse.create",
        json!({ "code": format!("WH-{short}"), "name": "PG Warehouse", "warehouse_type": "distribution" }),
    )
    .await;
    let wh_id = wh["result"]["id"].as_i64().expect("warehouse id");

    let wh_updated = apply_ok(
        &db,
        &policy,
        &tenant,
        "warehouse.update",
        json!({ "warehouse_id": wh_id, "changes": { "name": "PG Warehouse Prime" } }),
    )
    .await;
    assert_eq!(wh_updated["result"]["name"], "PG Warehouse Prime");

    let zone = apply_ok(
        &db,
        &policy,
        &tenant,
        "warehouse.zone.create",
        json!({ "warehouse_id": wh_id, "code": format!("Z-{short}"), "name": "Cold Zone" }),
    )
    .await;
    let zone_id = zone["result"]["id"].as_i64().expect("zone id");
    let zone_updated = apply_ok(
        &db,
        &policy,
        &tenant,
        "warehouse.zone.update",
        json!({ "zone_id": zone_id, "changes": { "name": "Cold Zone A" } }),
    )
    .await;
    assert_eq!(zone_updated["result"]["name"], "Cold Zone A");

    let loc = apply_ok(
        &db,
        &policy,
        &tenant,
        "warehouse.location.create",
        json!({ "warehouse_id": wh_id, "location_type": "pick", "zone": format!("Z-{short}") }),
    )
    .await;
    let loc_id = loc["result"]["id"].as_i64().expect("location id");

    let bin = apply_ok(
        &db,
        &policy,
        &tenant,
        "warehouse.bin.create",
        json!({ "warehouse_id": wh_id, "code": format!("BIN-{short}"), "bin_type": "pick", "capacity": "50" }),
    )
    .await;
    let bin_id = bin["result"]["id"].as_i64().expect("bin id");
    let bin_adj = apply_ok(
        &db,
        &policy,
        &tenant,
        "warehouse.bin.adjust_level",
        json!({ "bin_id": bin_id, "sku": sku, "quantity": "10", "reason": "opening count" }),
    )
    .await;
    assert_eq!(bin_adj["result"]["quantity_on_hand"], "10");

    // 2. Lots lifecycle
    let lot_number = format!("LOT-PG-{short}");
    let lot = apply_ok(
        &db,
        &policy,
        &tenant,
        "lots.create",
        json!({ "sku": sku, "lot_number": lot_number, "quantity": "20", "initial_location_id": 1 }),
    )
    .await;
    let lot_id: Uuid = serde_json::from_value(lot["result"]["id"].clone()).expect("lot uuid");

    let lot_updated = apply_ok(
        &db,
        &policy,
        &tenant,
        "lots.update",
        json!({ "lot_id": lot_id, "changes": { "notes": "PG lot verified" } }),
    )
    .await;
    assert_eq!(lot_updated["result"]["notes"], "PG lot verified");

    apply_ok(
        &db,
        &policy,
        &tenant,
        "lots.adjust",
        json!({ "lot_id": lot_id, "quantity_change": "5", "location_id": 1, "reason": "cycle count gain" }),
    )
    .await;

    let lot_res = apply_ok(
        &db,
        &policy,
        &tenant,
        "lots.reserve",
        json!({
            "lot_id": lot_id,
            "quantity": "4",
            "reference_type": "order",
            "reference_id": order.id.to_string()
        }),
    )
    .await;
    let lot_res_id: Uuid =
        serde_json::from_value(lot_res["result"].clone()).expect("lot reservation uuid");
    apply_ok(
        &db,
        &policy,
        &tenant,
        "lots.reservation.release",
        json!({ "reservation_id": lot_res_id }),
    )
    .await;

    let split_lot = apply_ok(
        &db,
        &policy,
        &tenant,
        "lots.split",
        json!({
            "lot_id": lot_id,
            "quantity": "5",
            "new_lot_number": format!("LOT-PG-SPLIT-{short}"),
            "reason": "sub-batch"
        }),
    )
    .await;
    assert_eq!(split_lot["result"]["lot_number"], format!("LOT-PG-SPLIT-{short}"));

    let cert = apply_ok(
        &db,
        &policy,
        &tenant,
        "lots.certificate.add",
        json!({
            "lot_id": lot_id,
            "certificate_type": "coa",
            "certificate_number": format!("COA-{short}"),
            "issued_by": "PG Lab"
        }),
    )
    .await;
    assert_eq!(cert["result"]["certificate_number"], format!("COA-{short}"));

    // 3. Serials lifecycle
    let serial = apply_ok(
        &db,
        &policy,
        &tenant,
        "serials.create",
        json!({ "sku": sku, "serial": format!("SER-PG-{short}"), "lot_number": lot_number }),
    )
    .await;
    let serial_id: Uuid =
        serde_json::from_value(serial["result"]["id"].clone()).expect("serial uuid");

    let serial_upd = apply_ok(
        &db,
        &policy,
        &tenant,
        "serials.update",
        json!({ "serial_id": serial_id, "changes": { "notes": "PG inspected" } }),
    )
    .await;
    assert_eq!(serial_upd["result"]["notes"], "PG inspected");

    let lot_quar = apply_ok(
        &db,
        &policy,
        &tenant,
        "serials.lot.quarantine",
        json!({ "lot_id": lot_id, "reason": "QA sweep" }),
    )
    .await;
    assert_eq!(lot_quar["result"].as_u64(), Some(1));

    let lot_rel = apply_ok(
        &db,
        &policy,
        &tenant,
        "serials.lot.release_quarantine",
        json!({ "lot_id": lot_id }),
    )
    .await;
    assert_eq!(lot_rel["result"].as_u64(), Some(1));

    let moved = apply_ok(
        &db,
        &policy,
        &tenant,
        "serials.move",
        json!({ "serial_id": serial_id, "to_location_id": loc_id, "notes": "staged" }),
    )
    .await;
    assert_eq!(moved["result"]["current_location_id"], loc_id);

    let ser_res = apply_ok(
        &db,
        &policy,
        &tenant,
        "serials.reserve",
        json!({
            "serial_id": serial_id,
            "reference_type": "order",
            "reference_id": order.id.to_string()
        }),
    )
    .await;
    let ser_res_id: Uuid =
        serde_json::from_value(ser_res["result"]["id"].clone()).expect("serial reservation uuid");
    apply_ok(
        &db,
        &policy,
        &tenant,
        "serials.reservation.confirm",
        json!({ "reservation_id": ser_res_id }),
    )
    .await;

    let sold = apply_ok(
        &db,
        &policy,
        &tenant,
        "serials.sell",
        json!({
            "serial_id": serial_id,
            "customer_id": customer.id,
            "order_id": order.id
        }),
    )
    .await;
    assert_eq!(sold["result"]["status"], "sold");

    let owned = apply_ok(
        &db,
        &policy,
        &tenant,
        "serials.ownership.transfer",
        json!({
            "serial_id": serial_id,
            "new_owner_id": customer.id.to_string(),
            "new_owner_type": "customer"
        }),
    )
    .await;
    assert_eq!(owned["result"]["current_owner_id"], customer.id.to_string());

    let scrap_serial = apply_ok(
        &db,
        &policy,
        &tenant,
        "serials.create",
        json!({ "sku": sku, "serial": format!("SER-SCRAP-{short}"), "lot_number": lot_number }),
    )
    .await;
    let scrap_id: Uuid =
        serde_json::from_value(scrap_serial["result"]["id"].clone()).expect("scrap serial uuid");
    let scrapped = apply_ok(
        &db,
        &policy,
        &tenant,
        "serials.scrap",
        json!({ "serial_id": scrap_id, "reason": "Destructive test unit" }),
    )
    .await;
    assert_eq!(scrapped["result"]["status"], "scrapped");

    // 4. Fulfillment pick -> staging -> pack -> carton -> label -> ship lifecycle
    apply_ok(
        &db,
        &policy,
        &tenant,
        "warehouse.inventory.adjust",
        json!({
            "location_id": loc_id,
            "sku": sku,
            "quantity": "10",
            "reason": "Receive shelf stock for picking"
        }),
    )
    .await;

    let pick = apply_ok(
        &db,
        &policy,
        &tenant,
        "fulfillment.pick.create",
        json!({
            "order_id": order.id,
            "order_item_id": order.items[0].id,
            "warehouse_id": wh_id,
            "sku": sku,
            "source_location_id": loc_id,
            "quantity_requested": "2"
        }),
    )
    .await;
    let pick_id: Uuid = serde_json::from_value(pick["result"]["id"].clone()).expect("pick uuid");
    apply_ok(
        &db,
        &policy,
        &tenant,
        "fulfillment.pick.assign",
        json!({ "pick_id": pick_id, "assigned_to": "picker-pg" }),
    )
    .await;
    apply_ok(&db, &policy, &tenant, "fulfillment.pick.start", json!({ "pick_id": pick_id })).await;
    let completed_pick = apply_ok(
        &db,
        &policy,
        &tenant,
        "fulfillment.pick.complete",
        json!({ "pick_id": pick_id, "quantity_picked": "2" }),
    )
    .await;
    assert_eq!(completed_pick["result"]["status"], "completed");

    let pick_short = apply_ok(
        &db,
        &policy,
        &tenant,
        "fulfillment.pick.create",
        json!({
            "order_id": order.id,
            "order_item_id": order.items[0].id,
            "warehouse_id": wh_id,
            "sku": sku,
            "source_location_id": loc_id,
            "quantity_requested": "1"
        }),
    )
    .await;
    let pick_short_id: Uuid =
        serde_json::from_value(pick_short["result"]["id"].clone()).expect("short pick uuid");
    let short_pick = apply_ok(
        &db,
        &policy,
        &tenant,
        "fulfillment.pick.report_short",
        json!({ "pick_id": pick_short_id, "short_quantity": "1", "reason": "One damaged unit" }),
    )
    .await;
    assert_eq!(short_pick["result"]["status"], "short");

    let pack = apply_ok(
        &db,
        &policy,
        &tenant,
        "fulfillment.pack.create",
        json!({ "order_id": order.id, "notes": "PG pack" }),
    )
    .await;
    let pack_id: Uuid = serde_json::from_value(pack["result"]["id"].clone()).expect("pack uuid");
    apply_ok(
        &db,
        &policy,
        &tenant,
        "fulfillment.pack.assign",
        json!({ "pack_task_id": pack_id, "assigned_to": "packer-pg" }),
    )
    .await;
    apply_ok(&db, &policy, &tenant, "fulfillment.pack.start", json!({ "pack_task_id": pack_id }))
        .await;

    let carton = apply_ok(
        &db,
        &policy,
        &tenant,
        "fulfillment.carton.add",
        json!({ "pack_task_id": pack_id, "package_type": "box", "weight_kg": "2.25" }),
    )
    .await;
    let carton_id: Uuid =
        serde_json::from_value(carton["result"]["id"].clone()).expect("carton uuid");
    apply_ok(
        &db,
        &policy,
        &tenant,
        "fulfillment.carton.item.add",
        json!({ "carton_id": carton_id, "sku": sku, "quantity": "2" }),
    )
    .await;
    let labeled_carton = apply_ok(
        &db,
        &policy,
        &tenant,
        "fulfillment.carton.mark_label_printed",
        json!({ "carton_id": carton_id }),
    )
    .await;
    assert_eq!(labeled_carton["result"]["label_printed"], true);

    let done_pack = apply_ok(
        &db,
        &policy,
        &tenant,
        "fulfillment.pack.complete",
        json!({ "pack_task_id": pack_id }),
    )
    .await;
    assert_eq!(done_pack["result"]["status"], "completed");

    let ship = apply_ok(
        &db,
        &policy,
        &tenant,
        "fulfillment.ship.create",
        json!({
            "order_id": order.id,
            "shipment_id": shipment.id,
            "pack_task_id": pack_id,
            "carrier": "UPS",
            "service_level": "ground"
        }),
    )
    .await;
    let ship_id: Uuid = serde_json::from_value(ship["result"]["id"].clone()).expect("ship uuid");
    apply_ok(
        &db,
        &policy,
        &tenant,
        "fulfillment.ship.assign",
        json!({ "ship_task_id": ship_id, "assigned_to": "dock-pg" }),
    )
    .await;
    let labeled_ship = apply_ok(
        &db,
        &policy,
        &tenant,
        "fulfillment.ship.print_label",
        json!({ "ship_task_id": ship_id, "label_url": "https://labels.example.invalid/pg" }),
    )
    .await;
    assert_eq!(labeled_ship["result"]["status"], "label_printed");

    let shipped = apply_ok(
        &db,
        &policy,
        &tenant,
        "fulfillment.ship.complete",
        json!({
            "ship_task_id": ship_id,
            "tracking_number": format!("1ZPG{short}"),
            "shipping_cost": "14.75"
        }),
    )
    .await;
    assert_eq!(shipped["result"]["status"], "shipped");

    assert!(db.kernel_outbox().verify_audit_chain_async().await.expect("verify chain").valid);
}
