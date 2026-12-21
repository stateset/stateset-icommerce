//! What the list and count filters select, on whichever backend runs this.
//!
//! `filter_fields_applied_gate.rs` proves every backend query *reads* every
//! field of its filter. This proves the fields do what they say: each case
//! builds a few rows, asks for a subset, and checks the list returns exactly
//! those rows and the count agrees. Every case here failed on at least one
//! backend before the predicates were shared between `list` and `count`.

use chrono::{DateTime, Duration, Utc};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use stateset_core::*;
use stateset_db::Database;
use uuid::Uuid;

/// `list(filter)` returns exactly the expected rows and `count(filter)` is
/// their number.
macro_rules! selects {
    ($what:literal, $filter:expr, $list:expr, $count:expr, [$($expected:expr),* $(,)?]) => {{
        let filter = $filter;
        let want = ids(&[$($expected.id.to_string()),*]);
        let rows = $list(filter.clone()).unwrap_or_else(|e| panic!("{}: list failed: {e}", $what));
        let got = ids(&rows.iter().map(|row| row.id.to_string()).collect::<Vec<_>>());
        assert_eq!(got, want, "{}: list", $what);
        let counted = $count(filter).unwrap_or_else(|e| panic!("{}: count failed: {e}", $what));
        assert_eq!(counted, want.len() as u64, "{}: count", $what);
    }};
}

/// `list(filter)` returns exactly the expected rows (for lists with no count).
macro_rules! lists {
    ($what:literal, $filter:expr, $list:expr, [$($expected:expr),* $(,)?]) => {{
        let want = ids(&[$($expected.id.to_string()),*]);
        let rows = $list($filter).unwrap_or_else(|e| panic!("{}: list failed: {e}", $what));
        let got = ids(&rows.iter().map(|row| row.id.to_string()).collect::<Vec<_>>());
        assert_eq!(got, want, "{}: list", $what);
    }};
}

fn ids(ids: &[String]) -> Vec<String> {
    let mut ids = ids.to_vec();
    ids.sort();
    ids
}

/// Paging cuts the same ordered rows the unpaged list returns: a limit with
/// an offset, an offset on its own, and a limit on its own. The backends
/// order some lists differently, so the expectation is taken from the
/// backend's own unpaged order.
fn pages(what: &str, list: impl Fn(Option<u32>, Option<u32>) -> Vec<String>) {
    let all = list(None, None);
    assert!(all.len() >= 3, "{what}: the fixture needs three rows, found {}", all.len());
    assert_eq!(list(Some(1), Some(1)), all[1..2], "{what}: limit 1 offset 1");
    assert_eq!(list(None, Some(2)), all[2..], "{what}: offset 2 with no limit");
    assert_eq!(list(Some(2), None), all[..2], "{what}: limit 2");
}

const PAUSE: std::time::Duration = std::time::Duration::from_millis(20);

/// Keep two writes apart, so their stored timestamps order them.
fn pause() {
    std::thread::sleep(PAUSE);
}

/// An instant strictly after everything written before the call and strictly
/// before everything written after it (Postgres keeps microseconds).
fn tick() -> DateTime<Utc> {
    pause();
    let now = Utc::now();
    pause();
    now
}

fn tag() -> String {
    Uuid::new_v4().simple().to_string()[..12].to_string()
}

fn customer(db: &dyn Database) -> CustomerId {
    db.customers()
        .create(CreateCustomer {
            email: format!("filters-{}@example.com", Uuid::new_v4()),
            first_name: "List".into(),
            last_name: "Filters".into(),
            ..Default::default()
        })
        .unwrap()
        .id
}

fn sent_invoice(db: &dyn Database, customer: CustomerId, amount: Decimal) -> Invoice {
    let invoice = db
        .invoices()
        .create(CreateInvoice {
            customer_id: customer,
            items: vec![CreateInvoiceItem {
                description: "Service".into(),
                quantity: dec!(1),
                unit_price: amount,
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap();
    db.invoices().send(invoice.id).unwrap()
}

fn warehouse_with_location(db: &dyn Database) -> (i32, i32) {
    let tag = tag();
    let warehouse = db
        .warehouse()
        .create_warehouse(CreateWarehouse {
            code: format!("LF-{tag}"),
            name: "List filters".into(),
            warehouse_type: WarehouseType::Distribution,
            ..Default::default()
        })
        .unwrap();
    let location = db
        .warehouse()
        .create_location(CreateLocation {
            warehouse_id: warehouse.id,
            code: Some(format!("L-{}", &tag[..8])),
            location_type: LocationType::Bulk,
            is_pickable: Some(true),
            is_receivable: Some(true),
            ..Default::default()
        })
        .unwrap();
    (warehouse.id, location.id)
}

pub(crate) fn payments(db: &dyn Database) {
    let repo = db.payments();
    let pay = |method, processor: &str, currency, amount| {
        repo.create(CreatePayment {
            payment_method: method,
            processor: Some(processor.into()),
            currency: Some(currency),
            amount,
            ..Default::default()
        })
        .unwrap()
    };
    let card = pay(PaymentMethodType::CreditCard, "stripe", CurrencyCode::USD, dec!(10.05));
    let mid = tick();
    let wire = pay(PaymentMethodType::BankTransfer, "adyen", CurrencyCode::EUR, dec!(250));
    pause();
    let big = pay(PaymentMethodType::BankTransfer, "adyen", CurrencyCode::EUR, dec!(500));

    let list = |f: PaymentFilter| repo.list(f);
    let count = |f: PaymentFilter| repo.count(f);
    selects!(
        "payment_method",
        PaymentFilter { payment_method: Some(PaymentMethodType::CreditCard), ..Default::default() },
        list,
        count,
        [card]
    );
    selects!(
        "processor",
        PaymentFilter { processor: Some("adyen".into()), ..Default::default() },
        list,
        count,
        [wire, big]
    );
    selects!(
        "currency",
        PaymentFilter { currency: Some(CurrencyCode::USD), ..Default::default() },
        list,
        count,
        [card]
    );
    // One cent above the card payment leaves it out; its own amount as the
    // upper bound keeps it in.
    selects!(
        "min_amount",
        PaymentFilter { min_amount: Some(dec!(10.06)), ..Default::default() },
        list,
        count,
        [wire, big]
    );
    selects!(
        "max_amount",
        PaymentFilter { max_amount: Some(dec!(10.05)), ..Default::default() },
        list,
        count,
        [card]
    );
    selects!(
        "from_date",
        PaymentFilter { from_date: Some(mid), ..Default::default() },
        list,
        count,
        [wire, big]
    );
    selects!(
        "to_date",
        PaymentFilter { to_date: Some(mid), ..Default::default() },
        list,
        count,
        [card]
    );
    // The page is cut after the amount bound, newest first.
    lists!(
        "min_amount page",
        PaymentFilter {
            min_amount: Some(dec!(100)),
            limit: Some(1),
            offset: Some(1),
            ..Default::default()
        },
        list,
        [wire]
    );
}

pub(crate) fn invoices(db: &dyn Database) {
    let repo = db.invoices();
    let customer = customer(db);
    let now = Utc::now();
    let invoice = |kind, price, due_in_days| {
        repo.create(CreateInvoice {
            customer_id: customer,
            invoice_type: Some(kind),
            due_date: Some(now + Duration::days(due_in_days)),
            items: vec![CreateInvoiceItem {
                description: "Service".into(),
                quantity: dec!(1),
                unit_price: price,
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap()
    };
    let small = invoice(InvoiceType::Standard, dec!(20), 10);
    let mid = tick();
    let big = invoice(InvoiceType::Proforma, dec!(200), 40);

    let list = |f: InvoiceFilter| repo.list(f);
    let count = |f: InvoiceFilter| repo.count(f);
    let scoped = || InvoiceFilter { customer_id: Some(customer), ..Default::default() };
    selects!(
        "invoice_type",
        InvoiceFilter { invoice_type: Some(InvoiceType::Proforma), ..scoped() },
        list,
        count,
        [big]
    );
    selects!(
        "min_total",
        InvoiceFilter { min_total: Some(dec!(100)), ..scoped() },
        list,
        count,
        [big]
    );
    selects!(
        "max_total",
        InvoiceFilter { max_total: Some(dec!(100)), ..scoped() },
        list,
        count,
        [small]
    );
    selects!(
        "min_balance",
        InvoiceFilter { min_balance: Some(dec!(100)), ..scoped() },
        list,
        count,
        [big]
    );
    selects!(
        "invoice_number",
        InvoiceFilter { invoice_number: Some(small.invoice_number.clone()), ..scoped() },
        list,
        count,
        [small]
    );
    selects!("from_date", InvoiceFilter { from_date: Some(mid), ..scoped() }, list, count, [big]);
    selects!("to_date", InvoiceFilter { to_date: Some(mid), ..scoped() }, list, count, [small]);
    selects!(
        "due_from",
        InvoiceFilter { due_from: Some(now + Duration::days(20)), ..scoped() },
        list,
        count,
        [big]
    );
    selects!(
        "due_to",
        InvoiceFilter { due_to: Some(now + Duration::days(20)), ..scoped() },
        list,
        count,
        [small]
    );
}

pub(crate) fn carts(db: &dyn Database) {
    let repo = db.carts();
    let cart = |email: &str, with_item: bool| {
        repo.create(CreateCart {
            customer_email: Some(email.into()),
            items: with_item.then(|| {
                vec![AddCartItem {
                    product_id: None,
                    variant_id: None,
                    sku: "LF-CART".into(),
                    name: "Widget".into(),
                    description: None,
                    image_url: None,
                    quantity: 1,
                    unit_price: dec!(5),
                    original_price: None,
                    weight: None,
                    requires_shipping: None,
                    metadata: None,
                }]
            }),
            ..Default::default()
        })
        .unwrap()
    };
    let empty = cart("empty@example.com", false);
    let mid = tick();
    let full = cart("full@example.com", true);
    let left = cart("left@example.com", true);
    let left = repo.abandon(left.id).unwrap();

    let list = |f: CartFilter| repo.list(f);
    let count = |f: CartFilter| repo.count(f);
    selects!(
        "customer_email",
        CartFilter { customer_email: Some("full@example.com".into()), ..Default::default() },
        list,
        count,
        [full]
    );
    selects!(
        "has_items",
        CartFilter { has_items: Some(true), ..Default::default() },
        list,
        count,
        [full, left]
    );
    selects!(
        "has_items false",
        CartFilter { has_items: Some(false), ..Default::default() },
        list,
        count,
        [empty]
    );
    selects!(
        "is_abandoned",
        CartFilter { is_abandoned: Some(true), ..Default::default() },
        list,
        count,
        [left]
    );
    selects!(
        "created_after",
        CartFilter { created_after: Some(mid), ..Default::default() },
        list,
        count,
        [full, left]
    );
    selects!(
        "created_before",
        CartFilter { created_before: Some(mid), ..Default::default() },
        list,
        count,
        [empty]
    );
}

pub(crate) fn lots(db: &dyn Database) {
    let repo = db.lots();
    let (_, shelf) = warehouse_with_location(db);
    let (_, other_shelf) = warehouse_with_location(db);
    let now = Utc::now();
    let work_order = Uuid::new_v4();
    let purchase_order = Uuid::new_v4();
    let supplier = Uuid::new_v4();
    let sku = format!("LF-LOT-{}", tag());
    let lot = |name: &str,
               expires: Option<DateTime<Utc>>,
               supplier_id: Option<Uuid>,
               work_order_id: Option<Uuid>,
               purchase_order_id: Option<Uuid>,
               location: i32| {
        repo.create(CreateLot {
            lot_number: Some(format!("LF-{name}-{}", tag())),
            sku: sku.clone(),
            quantity: dec!(5.00),
            production_date: None,
            expiration_date: expires,
            best_before_date: None,
            supplier_lot: None,
            supplier_id,
            work_order_id,
            purchase_order_id,
            cost_per_unit: None,
            attributes: None,
            notes: None,
            initial_location_id: Some(location),
        })
        .unwrap()
    };
    let soon =
        lot("SOON", Some(now + Duration::days(10)), Some(supplier), Some(work_order), None, shelf);
    let late =
        lot("LATE", Some(now + Duration::days(100)), None, None, Some(purchase_order), shelf);
    let keeps = lot("KEEPS", None, None, None, None, other_shelf);
    // Used up: its remaining quantity is stored as `0.00`, not `0`.
    let spent = lot("SPENT", None, None, None, None, other_shelf);
    repo.consume(ConsumeLot {
        lot_id: spent.id,
        quantity: dec!(5.00),
        reference_type: "test".into(),
        reference_id: Uuid::new_v4(),
        location_id: Some(other_shelf),
        performed_by: None,
    })
    .unwrap();

    let list = |f: LotFilter| repo.list(f);
    let count = |f: LotFilter| repo.count(f);
    let scoped = || LotFilter { sku: Some(sku.clone()), ..Default::default() };
    selects!(
        "work_order_id",
        LotFilter { work_order_id: Some(work_order), ..scoped() },
        list,
        count,
        [soon]
    );
    selects!(
        "purchase_order_id",
        LotFilter { purchase_order_id: Some(purchase_order), ..scoped() },
        list,
        count,
        [late]
    );
    selects!(
        "supplier_id",
        LotFilter { supplier_id: Some(supplier), ..scoped() },
        list,
        count,
        [soon]
    );
    selects!(
        "lot_number",
        LotFilter { lot_number: Some(late.lot_number.clone()), ..scoped() },
        list,
        count,
        [late]
    );
    // A lot with no expiry is on neither side of an expiry bound.
    selects!(
        "expiring_before",
        LotFilter { expiring_before: Some(now + Duration::days(30)), ..scoped() },
        list,
        count,
        [soon]
    );
    selects!(
        "expiring_after",
        LotFilter { expiring_after: Some(now + Duration::days(30)), ..scoped() },
        list,
        count,
        [late]
    );
    selects!(
        "has_quantity",
        LotFilter { has_quantity: Some(true), ..scoped() },
        list,
        count,
        [soon, late, keeps]
    );
    // The spent lot left its shelf with its last unit.
    selects!(
        "location_id",
        LotFilter { location_id: Some(other_shelf), ..scoped() },
        list,
        count,
        [keeps]
    );
    selects!(
        "location_id shelf",
        LotFilter { location_id: Some(shelf), ..scoped() },
        list,
        count,
        [soon, late]
    );
}

pub(crate) fn warranties(db: &dyn Database) {
    let repo = db.warranties();
    let owner = customer(db);
    let neighbour = customer(db);
    let now = Utc::now();
    let sku = format!("LF-W-{}", tag());
    let warranty = |who, ends_in_days| {
        repo.create(CreateWarranty {
            customer_id: who,
            sku: Some(sku.clone()),
            end_date: Some(now + Duration::days(ends_in_days)),
            ..Default::default()
        })
        .unwrap()
    };
    let soon = warranty(owner, 10);
    let later = warranty(owner, 200);
    let theirs = warranty(neighbour, 300);

    let list = |f: WarrantyFilter| repo.list(f);
    let count = |f: WarrantyFilter| repo.count(f);
    selects!(
        "expiring_within_days",
        WarrantyFilter {
            sku: Some(sku.clone()),
            expiring_within_days: Some(30),
            ..Default::default()
        },
        list,
        count,
        [soon]
    );
    selects!(
        "expiring_within_days 250",
        WarrantyFilter {
            sku: Some(sku.clone()),
            expiring_within_days: Some(250),
            ..Default::default()
        },
        list,
        count,
        [soon, later]
    );
    // A window too long to add to the clock has no end: every warranty that
    // is still to expire. SQLite used to overflow on it and PostgreSQL to
    // refuse it with "timestamp out of range".
    selects!(
        "expiring_within_days beyond the calendar",
        WarrantyFilter {
            sku: Some(sku.clone()),
            expiring_within_days: Some(i32::MAX),
            ..Default::default()
        },
        list,
        count,
        [soon, later, theirs]
    );
    // Nothing expires within a window that has already closed.
    selects!(
        "expiring_within_days negative",
        WarrantyFilter {
            sku: Some(sku.clone()),
            expiring_within_days: Some(-1),
            ..Default::default()
        },
        list,
        count,
        []
    );

    let claim = |warranty: &Warranty| {
        repo.create_claim(CreateWarrantyClaim {
            warranty_id: warranty.id,
            issue_description: "Stopped working".into(),
            ..Default::default()
        })
        .unwrap()
    };
    let first = claim(&soon);
    let mid = tick();
    let second = claim(&later);
    let third = claim(&theirs);
    repo.approve_claim(second.id).unwrap();
    let second = repo.complete_claim(second.id, ClaimResolution::Replacement).unwrap();

    let list = |f: WarrantyClaimFilter| repo.list_claims(f);
    let count = |f: WarrantyClaimFilter| repo.count_claims(f);
    selects!(
        "claim resolution",
        WarrantyClaimFilter {
            resolution: Some(ClaimResolution::Replacement),
            ..Default::default()
        },
        list,
        count,
        [second]
    );
    selects!(
        "claim customer_id",
        WarrantyClaimFilter { customer_id: Some(neighbour), ..Default::default() },
        list,
        count,
        [third]
    );
    selects!(
        "claim from_date",
        WarrantyClaimFilter { from_date: Some(mid), ..Default::default() },
        list,
        count,
        [second, third]
    );
    selects!(
        "claim to_date",
        WarrantyClaimFilter { to_date: Some(mid), ..Default::default() },
        list,
        count,
        [first]
    );
}

pub(crate) fn warehouse(db: &dyn Database) {
    let repo = db.warehouse();
    let tag = tag();
    let warehouse = repo
        .create_warehouse(CreateWarehouse {
            code: format!("LF-{tag}"),
            name: "List filters".into(),
            warehouse_type: WarehouseType::Distribution,
            ..Default::default()
        })
        .unwrap();
    let location = |code: &str, max_weight_kg: Option<Decimal>| {
        repo.create_location(CreateLocation {
            warehouse_id: warehouse.id,
            code: Some(format!("{code}-{}", &tag[..6])),
            location_type: LocationType::Bulk,
            max_weight_kg,
            is_pickable: Some(true),
            is_receivable: Some(true),
            ..Default::default()
        })
        .unwrap()
    };
    // No declared maximum never fills; a declared maximum of zero is full.
    let open = location("A-OPEN", None);
    let roomy = location("B-ROOMY", Some(dec!(100)));
    let full = location("C-FULL", Some(dec!(0)));

    let list = |f: LocationFilter| repo.list_locations(f);
    let count = |f: LocationFilter| repo.count_locations(f);
    let scoped = |has_capacity| LocationFilter {
        warehouse_id: Some(warehouse.id),
        has_capacity,
        ..Default::default()
    };
    selects!("has_capacity", scoped(Some(true)), list, count, [open, roomy]);
    selects!("has_capacity false", scoped(Some(false)), list, count, [full]);
    // The page is cut after the capacity filter, in code order.
    lists!(
        "has_capacity page",
        LocationFilter { limit: Some(1), offset: Some(1), ..scoped(Some(true)) },
        list,
        [roomy]
    );

    let sku = format!("LF-MOVE-{tag}");
    repo.adjust_inventory(AdjustLocationInventory {
        location_id: open.id,
        sku: sku.clone(),
        lot_id: None,
        quantity: dec!(10),
        reason: "Opening stock".into(),
        reference_type: None,
        reference_id: None,
        performed_by: None,
    })
    .unwrap();
    let mid = tick();
    let moved = repo
        .move_inventory(MoveInventory {
            from_location_id: open.id,
            to_location_id: roomy.id,
            sku: sku.clone(),
            lot_id: None,
            quantity: dec!(4),
            reason: None,
            performed_by: None,
        })
        .unwrap();

    // Whatever else the engine records as a movement, the count of a filtered
    // list is the length of that list, and the transfer is where it belongs.
    let agrees = |what: &str, filter: MovementFilter| -> Vec<String> {
        let rows = repo
            .get_movements(filter.clone())
            .unwrap_or_else(|e| panic!("{what}: list failed: {e}"));
        let counted =
            repo.count_movements(filter).unwrap_or_else(|e| panic!("{what}: count failed: {e}"));
        assert_eq!(counted, rows.len() as u64, "{what}: count");
        rows.iter().map(|row| row.id.to_string()).collect()
    };
    let moved_id = moved.id.to_string();
    let everything = agrees("movements", MovementFilter::default());
    assert!(everything.contains(&moved_id));
    assert_eq!(
        agrees(
            "movement location_id",
            MovementFilter { location_id: Some(roomy.id), ..Default::default() }
        ),
        vec![moved_id.clone()]
    );
    assert!(
        agrees(
            "movement location_id elsewhere",
            MovementFilter { location_id: Some(full.id), ..Default::default() }
        )
        .is_empty()
    );
    assert!(
        agrees("movement sku", MovementFilter { sku: Some(sku), ..Default::default() })
            .contains(&moved_id)
    );
    assert!(
        agrees(
            "movement sku elsewhere",
            MovementFilter { sku: Some("LF-NO-SUCH-SKU".into()), ..Default::default() }
        )
        .is_empty()
    );
    assert!(
        agrees(
            "movement lot_id",
            MovementFilter { lot_id: Some(Uuid::new_v4()), ..Default::default() }
        )
        .is_empty()
    );
    assert_eq!(
        agrees(
            "movement from_date",
            MovementFilter {
                warehouse_id: Some(warehouse.id),
                from_date: Some(mid),
                ..Default::default()
            }
        ),
        vec![moved_id.clone()]
    );
    assert!(
        !agrees(
            "movement to_date",
            MovementFilter {
                warehouse_id: Some(warehouse.id),
                to_date: Some(mid),
                ..Default::default()
            }
        )
        .contains(&moved_id)
    );
}

pub(crate) fn put_aways(db: &dyn Database) {
    let receiving = db.receiving();
    let put_away = |warehouse: i32, location: i32| {
        let sku = format!("LF-PA-{}", tag());
        let receipt = receiving
            .create_receipt(CreateReceipt {
                warehouse_id: warehouse,
                items: vec![CreateReceiptItem {
                    sku: sku.clone(),
                    expected_quantity: dec!(3),
                    ..Default::default()
                }],
                ..Default::default()
            })
            .unwrap();
        receiving.start_receiving(receipt.id).unwrap();
        let line = receiving.get_receipt_items(receipt.id).unwrap()[0].id;
        receiving
            .receive_items(ReceiveItems {
                receipt_id: receipt.id,
                items: vec![ReceiveItemLine {
                    receipt_item_id: line,
                    quantity_received: dec!(3),
                    quantity_rejected: None,
                    rejection_reason: None,
                    lot_number: None,
                    serial_numbers: None,
                    expiration_date: None,
                    notes: None,
                }],
                receiving_location_id: Some(location),
                received_by: None,
            })
            .unwrap();
        receiving.complete_receiving(receipt.id).unwrap();
        pause();
        receiving
            .create_put_away(CreatePutAway {
                receipt_id: receipt.id,
                receipt_item_id: line,
                sku,
                from_location_id: None,
                to_location_id: location,
                quantity: dec!(3),
                lot_id: None,
                assigned_to: None,
                notes: None,
            })
            .unwrap()
    };
    let (north, north_shelf) = warehouse_with_location(db);
    let (south, south_shelf) = warehouse_with_location(db);
    let first = put_away(north, north_shelf);
    let second = put_away(north, north_shelf);
    let third = put_away(north, north_shelf);
    let elsewhere = put_away(south, south_shelf);

    let list = |f: PutAwayFilter| receiving.list_put_aways(f);
    let count = |f: PutAwayFilter| receiving.count_put_aways(f);
    selects!(
        "put-away warehouse_id",
        PutAwayFilter { warehouse_id: Some(north), ..Default::default() },
        list,
        count,
        [first, second, third]
    );
    selects!(
        "put-away warehouse_id south",
        PutAwayFilter { warehouse_id: Some(south), ..Default::default() },
        list,
        count,
        [elsewhere]
    );
    pages("put-aways", |limit, offset| {
        receiving
            .list_put_aways(PutAwayFilter {
                warehouse_id: Some(north),
                limit,
                offset,
                ..Default::default()
            })
            .unwrap()
            .iter()
            .map(|row| row.id.to_string())
            .collect()
    });
}

pub(crate) fn pack_tasks(db: &dyn Database) {
    let fulfillment = db.fulfillment();
    for _ in 0..3 {
        fulfillment.create_pack(CreatePackTask { order_id: OrderId::new(), notes: None }).unwrap();
        pause();
    }
    pages("pack tasks", |limit, offset| {
        fulfillment
            .list_packs(PackTaskFilter { limit, offset, ..Default::default() })
            .unwrap()
            .iter()
            .map(|row| row.id.to_string())
            .collect()
    });
}

pub(crate) fn credit(db: &dyn Database) {
    let repo = db.credit();
    let account = |risk| {
        pause();
        repo.create_credit_account(CreateCreditAccount {
            customer_id: customer(db),
            credit_limit: dec!(1000),
            risk_rating: Some(risk),
            ..Default::default()
        })
        .unwrap()
    };
    let low = account(RiskRating::Low);
    let high = account(RiskRating::High);
    let other_high = account(RiskRating::High);
    lists!(
        "risk_rating",
        CreditAccountFilter { risk_rating: Some(RiskRating::High), ..Default::default() },
        |f| repo.list_credit_accounts(f),
        [high, other_high]
    );
    pages("credit accounts", |limit, offset| {
        repo.list_credit_accounts(CreditAccountFilter { limit, offset, ..Default::default() })
            .unwrap()
            .iter()
            .map(|row| row.id.to_string())
            .collect()
    });

    let apply = || {
        repo.submit_application(SubmitCreditApplication {
            customer_id: customer(db),
            requested_limit: dec!(500),
            ..Default::default()
        })
        .unwrap()
    };
    let first = apply();
    let mid = tick();
    let second = apply();
    pause();
    let third = apply();
    lists!(
        "application from_date",
        CreditApplicationFilter { from_date: Some(mid), ..Default::default() },
        |f| repo.list_applications(f),
        [second, third]
    );
    lists!(
        "application to_date",
        CreditApplicationFilter { to_date: Some(mid), ..Default::default() },
        |f| repo.list_applications(f),
        [first]
    );
    pages("credit applications", |limit, offset| {
        repo.list_applications(CreditApplicationFilter { limit, offset, ..Default::default() })
            .unwrap()
            .iter()
            .map(|row| row.id.to_string())
            .collect()
    });

    let charge = |amount| {
        repo.record_transaction(RecordCreditTransaction {
            customer_id: low.customer_id,
            transaction_type: CreditTransactionType::Charge,
            amount,
            reference_type: None,
            reference_id: None,
            notes: None,
        })
        .unwrap()
    };
    let before = charge(dec!(10));
    let mid = tick();
    let after = charge(dec!(20));
    pause();
    let last = charge(dec!(30));
    let scoped =
        || CreditTransactionFilter { customer_id: Some(low.customer_id), ..Default::default() };
    lists!(
        "transaction from_date",
        CreditTransactionFilter { from_date: Some(mid), ..scoped() },
        |f| repo.list_transactions(f),
        [after, last]
    );
    lists!(
        "transaction to_date",
        CreditTransactionFilter { to_date: Some(mid), ..scoped() },
        |f| repo.list_transactions(f),
        [before]
    );
    pages("credit transactions", |limit, offset| {
        repo.list_transactions(CreditTransactionFilter { limit, offset, ..scoped() })
            .unwrap()
            .iter()
            .map(|row| row.id.to_string())
            .collect()
    });
}

pub(crate) fn receivables(db: &dyn Database) {
    let ar = db.accounts_receivable();
    let customer = customer(db);
    let invoices: Vec<Invoice> = (0..3).map(|_| sent_invoice(db, customer, dec!(100))).collect();

    let log = |invoice: &Invoice, kind| {
        ar.log_collection_activity(CreateCollectionActivity {
            invoice_id: invoice.id.into(),
            activity_type: kind,
            dunning_letter_type: None,
            notes: None,
            contact_method: None,
            contact_result: None,
            promise_to_pay_date: None,
            promise_to_pay_amount: None,
            performed_by: None,
        })
        .unwrap()
    };
    let call = log(&invoices[0], CollectionActivityType::PhoneCall);
    let mid = tick();
    let email = log(&invoices[1], CollectionActivityType::Email);
    pause();
    let note = log(&invoices[2], CollectionActivityType::Note);
    let scoped =
        || CollectionActivityFilter { customer_id: Some(customer.into()), ..Default::default() };
    lists!(
        "activity from_date",
        CollectionActivityFilter { from_date: Some(mid), ..scoped() },
        |f| ar.list_collection_activities(f),
        [email, note]
    );
    lists!(
        "activity to_date",
        CollectionActivityFilter { to_date: Some(mid), ..scoped() },
        |f| ar.list_collection_activities(f),
        [call]
    );
    pages("collection activities", |limit, offset| {
        ar.list_collection_activities(CollectionActivityFilter { limit, offset, ..scoped() })
            .unwrap()
            .iter()
            .map(|row| row.id.to_string())
            .collect()
    });

    let write_off = |invoice: &Invoice, reason| {
        pause();
        ar.create_write_off(CreateWriteOff {
            invoice_id: invoice.id.into(),
            amount: dec!(1),
            reason,
            notes: None,
            approved_by: None,
        })
        .unwrap()
    };
    let small = write_off(&invoices[0], WriteOffReason::SmallBalance);
    let dispute = write_off(&invoices[1], WriteOffReason::CustomerDispute);
    let other = write_off(&invoices[2], WriteOffReason::SmallBalance);
    let scoped = || WriteOffFilter { customer_id: Some(customer.into()), ..Default::default() };
    lists!(
        "write-off reason",
        WriteOffFilter { reason: Some(WriteOffReason::SmallBalance), ..scoped() },
        |f| ar.list_write_offs(f),
        [small, other]
    );
    // The range is by calendar day, inclusive at both ends: an instant later
    // today still includes what was written off earlier today.
    let now = Utc::now();
    lists!(
        "write-off from_date today",
        WriteOffFilter { from_date: Some(now), to_date: Some(now), ..scoped() },
        |f| ar.list_write_offs(f),
        [small, dispute, other]
    );
    lists!(
        "write-off from_date tomorrow",
        WriteOffFilter { from_date: Some(now + Duration::days(1)), ..scoped() },
        |f| ar.list_write_offs(f),
        []
    );
    lists!(
        "write-off to_date yesterday",
        WriteOffFilter { to_date: Some(now - Duration::days(1)), ..scoped() },
        |f| ar.list_write_offs(f),
        []
    );
    pages("write-offs", |limit, offset| {
        ar.list_write_offs(WriteOffFilter { limit, offset, ..scoped() })
            .unwrap()
            .iter()
            .map(|row| row.id.to_string())
            .collect()
    });
}

pub(crate) fn backorders(db: &dyn Database) {
    let repo = db.backorder();
    let customer: Uuid = customer(db).into();
    let now = Utc::now();
    let backorder = |expected_in_days: Option<i64>| {
        pause();
        repo.create_backorder(CreateBackorder {
            order_id: Uuid::new_v4(),
            order_line_id: None,
            customer_id: customer,
            sku: "LF-BACKORDER".into(),
            quantity: dec!(1),
            priority: None,
            expected_date: expected_in_days.map(|days| now + Duration::days(days)),
            promised_date: None,
            source_location_id: None,
            notes: None,
        })
        .unwrap()
    };
    let soon = backorder(Some(5));
    let _late = backorder(Some(50));
    // No expected date: not expected before anything.
    let _unknown = backorder(None);
    let scoped = || BackorderFilter { customer_id: Some(customer), ..Default::default() };
    lists!(
        "expected_before",
        BackorderFilter { expected_before: Some(now + Duration::days(20)), ..scoped() },
        |f| repo.list_backorders(f),
        [soon]
    );
    pages("backorders", |limit, offset| {
        repo.list_backorders(BackorderFilter { limit, offset, ..scoped() })
            .unwrap()
            .iter()
            .map(|row| row.id.to_string())
            .collect()
    });
}

pub(crate) fn inventory(db: &dyn Database) {
    let repo = db.inventory();
    let tag = tag().to_uppercase();
    let item = |name: &str, quantity, reorder_point| {
        repo.create_item(CreateInventoryItem {
            sku: format!("LF-{tag}-{name}"),
            name: name.into(),
            initial_quantity: Some(quantity),
            reorder_point,
            ..Default::default()
        })
        .unwrap()
    };
    // Exactly at the reorder point is not below it.
    let edge = item("A-EDGE", dec!(5), Some(dec!(5)));
    let low = item("B-LOW", dec!(4.999), Some(dec!(5)));
    let plenty = item("C-PLENTY", dec!(50), Some(dec!(5)));
    let untracked = item("D-UNTRACKED", dec!(1), None);

    let list = |f: InventoryFilter| repo.list(f);
    // A substring of the SKU, in any case.
    let scoped = || InventoryFilter {
        sku: Some(format!("lf-{}", tag.to_lowercase())),
        ..Default::default()
    };
    lists!("sku", scoped(), list, [edge, low, plenty, untracked]);
    lists!(
        "sku suffix",
        InventoryFilter { sku: Some(format!("{tag}-B-LOW")), ..Default::default() },
        list,
        [low]
    );
    lists!(
        "below_reorder_point",
        InventoryFilter { below_reorder_point: Some(true), ..scoped() },
        list,
        [low]
    );
    lists!(
        "below_reorder_point false",
        InventoryFilter { below_reorder_point: Some(false), ..scoped() },
        list,
        [edge, plenty, untracked]
    );
    // The page is cut after the reorder filter, in SKU order.
    lists!(
        "below_reorder_point page",
        InventoryFilter {
            below_reorder_point: Some(false),
            limit: Some(1),
            offset: Some(1),
            ..scoped()
        },
        list,
        [plenty]
    );
    lists!(
        "location_id elsewhere",
        InventoryFilter { location_id: Some(987_654), ..scoped() },
        list,
        []
    );
    let home = repo.get_stock(&low.sku).unwrap().unwrap().locations[0].location_id;
    lists!(
        "location_id",
        InventoryFilter { location_id: Some(home), ..scoped() },
        list,
        [edge, low, plenty, untracked]
    );
    lists!(
        "is_active",
        InventoryFilter { is_active: Some(true), ..scoped() },
        list,
        [edge, low, plenty, untracked]
    );
    lists!("is_active false", InventoryFilter { is_active: Some(false), ..scoped() }, list, []);
}

pub(crate) fn ledger_account_transactions(db: &dyn Database) {
    let gl = db.general_ledger();
    gl.initialize_chart_of_accounts().unwrap();
    let account = |number: &str| gl.get_account_by_number(number).unwrap().unwrap().id;
    let cash = account("1010");
    let revenue = account("4010");
    let day = |d| chrono::NaiveDate::from_ymd_opt(2026, 3, d).unwrap();
    let period = gl
        .create_period(CreateGlPeriod {
            period_name: "2026-03".into(),
            fiscal_year: 2026,
            period_number: 3,
            start_date: day(1),
            end_date: day(31),
        })
        .unwrap();
    gl.open_period(period.id).unwrap();
    let document = Uuid::new_v4();
    let entry = |d, description: &str, post: bool, source: Option<Uuid>| {
        let entry = gl
            .create_journal_entry(CreateJournalEntry {
                entry_date: day(d),
                entry_type: None,
                description: description.into(),
                lines: vec![
                    CreateJournalEntryLine::debit(cash, dec!(100), None),
                    CreateJournalEntryLine::credit(revenue, dec!(100), None),
                ],
                source_document_type: source.map(|_| "scheduled_adjustment".to_string()),
                source_document_id: source,
                auto_post: Some(false),
                fx: None,
            })
            .unwrap();
        if post { gl.post_journal_entry(entry.id, "controller").unwrap() } else { entry }
    };
    let alpha = entry(5, "Alpha sale", true, None);
    let beta = entry(10, "Beta sale", false, None);
    let gamma = entry(20, "Gamma sale", true, Some(document));

    // The cash lines an account query returns, as the entries they belong to.
    let entries = |filter: JournalEntryFilter| -> Vec<String> {
        ids(&gl
            .get_account_transactions(cash, filter)
            .unwrap()
            .iter()
            .map(|line| line.journal_entry_id.to_string())
            .collect::<Vec<_>>())
    };
    let of = |expected: &[&JournalEntry]| -> Vec<String> {
        ids(&expected.iter().map(|entry| entry.id.to_string()).collect::<Vec<_>>())
    };
    assert_eq!(entries(JournalEntryFilter::default()), of(&[&alpha, &beta, &gamma]));
    assert_eq!(
        entries(JournalEntryFilter {
            status: Some(JournalEntryStatus::Posted),
            ..Default::default()
        }),
        of(&[&alpha, &gamma]),
        "status"
    );
    assert_eq!(
        entries(JournalEntryFilter { from_date: Some(day(8)), ..Default::default() }),
        of(&[&beta, &gamma]),
        "from_date"
    );
    assert_eq!(
        entries(JournalEntryFilter { to_date: Some(day(8)), ..Default::default() }),
        of(&[&alpha]),
        "to_date"
    );
    assert_eq!(
        entries(JournalEntryFilter { search: Some("beta".into()), ..Default::default() }),
        of(&[&beta]),
        "search"
    );
    assert_eq!(
        entries(JournalEntryFilter {
            source_document_type: Some("scheduled_adjustment".into()),
            ..Default::default()
        }),
        of(&[&gamma]),
        "source_document_type"
    );
    assert_eq!(
        entries(JournalEntryFilter { source_document_id: Some(document), ..Default::default() }),
        of(&[&gamma]),
        "source_document_id"
    );
    assert_eq!(
        entries(JournalEntryFilter { period_id: Some(period.id), ..Default::default() }),
        of(&[&alpha, &beta, &gamma]),
        "period_id"
    );
    assert!(
        entries(JournalEntryFilter { period_id: Some(Uuid::new_v4()), ..Default::default() })
            .is_empty(),
        "period_id of another period"
    );
    assert_eq!(
        entries(JournalEntryFilter { entry_type: Some(alpha.entry_type), ..Default::default() }),
        of(&[&alpha, &beta, &gamma]),
        "entry_type"
    );
    assert!(
        entries(JournalEntryFilter {
            entry_type: Some(JournalEntryType::Closing),
            ..Default::default()
        })
        .is_empty(),
        "entry_type of no entry"
    );
    assert_eq!(
        entries(JournalEntryFilter { source: Some(alpha.source), ..Default::default() }),
        of(&[&alpha, &beta, &gamma]),
        "source"
    );
    assert!(
        entries(JournalEntryFilter {
            source: Some(JournalEntrySource::Import),
            ..Default::default()
        })
        .is_empty(),
        "source of no entry"
    );
    // Newest entry first on both backends.
    let ordered: Vec<String> = gl
        .get_account_transactions(cash, JournalEntryFilter::default())
        .unwrap()
        .iter()
        .map(|line| line.journal_entry_id.to_string())
        .collect();
    assert_eq!(ordered, [gamma.id.to_string(), beta.id.to_string(), alpha.id.to_string()]);
    pages("account transactions", |limit, offset| {
        gl.get_account_transactions(
            cash,
            JournalEntryFilter { limit, offset, ..Default::default() },
        )
        .unwrap()
        .iter()
        .map(|line| line.id.to_string())
        .collect()
    });
}

pub(crate) fn suppliers(db: &dyn Database) {
    let repo = db.purchase_orders();
    let tag = tag();
    let supplier = |name: &str, country: &str| {
        repo.create_supplier(CreateSupplier {
            name: format!("{name} {tag}"),
            country: Some(country.into()),
            ..Default::default()
        })
        .unwrap()
    };
    let acme = supplier("Acme Metals", "US");
    let apex = supplier("Apex Plastics", "DE");
    let zenith = supplier("Zenith Metals", "DE");

    let list = |f: SupplierFilter| repo.list_suppliers(f);
    let count = |f: SupplierFilter| repo.count_suppliers(f);
    selects!(
        "supplier name",
        SupplierFilter { name: Some(format!("metals {tag}")), ..Default::default() },
        list,
        count,
        [acme, zenith]
    );
    selects!(
        "supplier country",
        SupplierFilter {
            name: Some(tag.clone()),
            country: Some("DE".into()),
            ..Default::default()
        },
        list,
        count,
        [apex, zenith]
    );
}

pub(crate) fn quality(db: &dyn Database) {
    let repo = db.quality();
    let reference = Uuid::new_v4();
    let inspect = |kind, reference_type: &str, reference_id| {
        repo.create_inspection(CreateInspection {
            inspection_type: kind,
            reference_type: reference_type.into(),
            reference_id,
            inspector_id: None,
            scheduled_at: None,
            notes: None,
            items: vec![],
        })
        .unwrap()
    };
    let incoming = inspect(InspectionType::Incoming, "receipt", reference);
    let mid = tick();
    let finished = inspect(InspectionType::Final, "work_order", Uuid::new_v4());

    let list = |f: InspectionFilter| repo.list_inspections(f);
    let count = |f: InspectionFilter| repo.count_inspections(f);
    selects!(
        "inspection_type",
        InspectionFilter { inspection_type: Some(InspectionType::Final), ..Default::default() },
        list,
        count,
        [finished]
    );
    selects!(
        "inspection reference_type",
        InspectionFilter { reference_type: Some("receipt".into()), ..Default::default() },
        list,
        count,
        [incoming]
    );
    selects!(
        "inspection reference_id",
        InspectionFilter { reference_id: Some(reference), ..Default::default() },
        list,
        count,
        [incoming]
    );
    selects!(
        "inspection from_date",
        InspectionFilter { from_date: Some(mid), ..Default::default() },
        list,
        count,
        [finished]
    );
    selects!(
        "inspection to_date",
        InspectionFilter { to_date: Some(mid), ..Default::default() },
        list,
        count,
        [incoming]
    );

    let report = |source, sku: &str, lot: &str, assignee: &str| {
        repo.create_ncr(CreateNonConformance {
            inspection_id: None,
            source,
            severity: Severity::Minor,
            sku: sku.into(),
            lot_number: Some(lot.into()),
            serial_number: None,
            quantity_affected: dec!(1),
            description: "Scratched".into(),
            assigned_to: Some(assignee.into()),
        })
        .unwrap()
    };
    let supplied = report(NonConformanceSource::SupplierIssue, "LF-Q-A", "LOT-A", "ann");
    let mid = tick();
    let produced = report(NonConformanceSource::ProductionDefect, "LF-Q-B", "LOT-B", "bob");

    let list = |f: NonConformanceFilter| repo.list_ncrs(f);
    let count = |f: NonConformanceFilter| repo.count_ncrs(f);
    selects!(
        "ncr source",
        NonConformanceFilter {
            source: Some(NonConformanceSource::SupplierIssue),
            ..Default::default()
        },
        list,
        count,
        [supplied]
    );
    selects!(
        "ncr sku",
        NonConformanceFilter { sku: Some("LF-Q-B".into()), ..Default::default() },
        list,
        count,
        [produced]
    );
    selects!(
        "ncr lot_number",
        NonConformanceFilter { lot_number: Some("LOT-A".into()), ..Default::default() },
        list,
        count,
        [supplied]
    );
    selects!(
        "ncr assigned_to",
        NonConformanceFilter { assigned_to: Some("bob".into()), ..Default::default() },
        list,
        count,
        [produced]
    );
    selects!(
        "ncr from_date",
        NonConformanceFilter { from_date: Some(mid), ..Default::default() },
        list,
        count,
        [produced]
    );
    selects!(
        "ncr to_date",
        NonConformanceFilter { to_date: Some(mid), ..Default::default() },
        list,
        count,
        [supplied]
    );

    let (_, shelf) = warehouse_with_location(db);
    let (_, other_shelf) = warehouse_with_location(db);
    let hold = |location| {
        repo.create_hold(CreateQualityHold {
            sku: "LF-Q-HOLD".into(),
            lot_number: None,
            serial_number: None,
            location_id: Some(location),
            quantity: dec!(1),
            reason: "Under review".into(),
            hold_type: HoldType::Quarantine,
            ncr_id: None,
            inspection_id: None,
            placed_by: "qa".into(),
            expires_at: None,
        })
        .unwrap()
    };
    let held = hold(shelf);
    let _elsewhere = hold(other_shelf);
    lists!(
        "hold location_id",
        QualityHoldFilter { location_id: Some(shelf), ..Default::default() },
        |f| repo.list_holds(f),
        [held]
    );
}
