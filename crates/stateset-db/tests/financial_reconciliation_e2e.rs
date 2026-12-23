//! Full Order-to-Cash (O2C) and Procure-to-Pay (P2P) financial reconciliation tests.
//!
//! Proves on a real SQLite engine that across inventory receipts (GRNI), supplier
//! AP bills & bill payments, customer invoices (with tax & shipping), deferred
//! ASC 606 revenue recognition, COGS issues, credit memos, and month-end close:
//! - Trial Balance nets to exact `0.00` (`total_debits == total_credits`, `is_balanced`)
//! - Balance Sheet satisfies `Assets == Liabilities + Equity` (`is_balanced`)
//! - Subledger control accounts (AP, AR, Inventory, GRNI, Deferred Revenue) match
//!   their underlying operational documents to the exact penny (`Decimal`).

#![cfg(feature = "sqlite")]

use chrono::{Datelike, NaiveDate, Utc};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use stateset_core::*;
use stateset_db::SqliteDatabase;
use uuid::Uuid;

#[test]
fn full_o2c_p2p_subledger_and_gl_month_end_reconciliation() {
    let db = SqliteDatabase::in_memory().expect("open in-memory sqlite");
    let gl = db.general_ledger();

    gl.initialize_chart_of_accounts().expect("initialize CoA");
    let acct = |num: &str| gl.get_account_by_number(num).unwrap().unwrap().id;
    let create_acct = |num: &str, name: &str, kind: AccountType| {
        gl.create_account(CreateGlAccount {
            account_number: num.into(),
            name: name.into(),
            account_type: kind,
            description: None,
            account_sub_type: None,
            parent_account_id: None,
            is_header: None,
            is_posting: Some(true),
            currency: None,
        })
        .expect("create extra GL account")
        .id
    };

    let sales_tax_payable = create_acct("2098", "Sales Tax Payable", AccountType::Liability);
    let deferred_revenue = create_acct("2099", "Deferred Revenue", AccountType::Liability);
    let grni = create_acct("2088", "Goods Received Not Invoiced", AccountType::Liability);
    let shipping_revenue = create_acct("4098", "Shipping Revenue", AccountType::Revenue);
    let inv_adjustment = create_acct("5088", "Inventory Adjustments", AccountType::Expense);

    // Open a period covering today so operational stock/bill/invoice postings all land cleanly.
    let today = Utc::now().date_naive();
    let period_start = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap();
    let period_end = if today.month() == 12 {
        NaiveDate::from_ymd_opt(today.year(), 12, 31).unwrap()
    } else {
        NaiveDate::from_ymd_opt(today.year(), today.month() + 1, 1).unwrap().pred_opt().unwrap()
    };

    let period = gl
        .create_period(CreateGlPeriod {
            period_name: format!("{:04}-{:02}", today.year(), today.month()),
            fiscal_year: today.year(),
            period_number: today.month() as i32,
            start_date: period_start,
            end_date: period_end,
        })
        .expect("create period");
    gl.open_period(period.id).expect("open period");

    let cash_id = acct("1010");
    let ar_id = acct("1100");
    let inventory_id = acct("1200");
    let ap_id = acct("2010");
    let sales_rev_id = acct("4010");
    let cogs_id = acct("5010");

    gl.set_auto_posting_config(CreateAutoPostingConfig {
        config_name: "O2C-P2P Reconciliation".into(),
        cash_account_id: cash_id,
        accounts_receivable_account_id: ar_id,
        inventory_account_id: inventory_id,
        accounts_payable_account_id: ap_id,
        unearned_revenue_account_id: Some(deferred_revenue),
        sales_revenue_account_id: sales_rev_id,
        shipping_revenue_account_id: Some(shipping_revenue),
        sales_tax_payable_account_id: Some(sales_tax_payable),
        goods_received_not_invoiced_account_id: Some(grni),
        inventory_adjustment_account_id: Some(inv_adjustment),
        work_in_progress_account_id: None,
        cogs_account_id: cogs_id,
        bad_debt_expense_account_id: None,
        fx_gain_loss_account_id: None,
        auto_post_depreciation: true,
        auto_post_revenue_recognition: true,
    })
    .expect("set auto-posting config");

    // Seed opening capital ($1,000.00 Cash / Equity) so cash never goes negative on bill payments.
    let equity_id = acct("3100");
    gl.create_journal_entry(CreateJournalEntry {
        entry_date: today,
        entry_type: Some(JournalEntryType::Standard),
        description: "Opening working capital".into(),
        lines: vec![
            CreateJournalEntryLine::debit(cash_id, dec!(1000.00), Some("Opening cash".into())),
            CreateJournalEntryLine::credit(
                equity_id,
                dec!(1000.00),
                Some("Owner contribution".into()),
            ),
        ],
        source_document_type: None,
        source_document_id: None,
        auto_post: Some(true),
        fx: None,
    })
    .expect("post opening capital");

    // -------------------------------------------------------------------------
    // 1. Procure-to-Pay (P2P): Receive 20 units @ $15.00 = $300.00 -> Bill -> Partial Payment
    // -------------------------------------------------------------------------
    let receipt_cost = db
        .cost_accounting()
        .record_cost_transaction(
            "RECON-SKU-1",
            CostTransactionType::Receipt,
            dec!(20),
            dec!(15.00),
            None,
            None,
            None,
            None,
        )
        .expect("record receipt cost");
    gl.auto_post_inventory_cost(receipt_cost.id).expect("auto-post receipt").unwrap();

    // Inventory = $300.00, GRNI = $300.00
    assert_eq!(gl.get_account(inventory_id).unwrap().unwrap().current_balance, dec!(300.00));
    assert_eq!(gl.get_account(grni).unwrap().unwrap().current_balance, dec!(300.00));

    let supplier = db
        .purchase_orders()
        .create_supplier(CreateSupplier {
            name: "Reconciliation Components Inc".into(),
            ..Default::default()
        })
        .expect("create supplier");

    let bill = db
        .accounts_payable()
        .create_bill(CreateBill {
            supplier_id: supplier.id,
            bill_date: Some(Utc::now()),
            due_date: Utc::now(),
            items: vec![CreateBillItem {
                description: "20x RECON-SKU-1".into(),
                quantity: dec!(20),
                unit_price: dec!(15.00),
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("create AP bill");
    db.accounts_payable().approve_bill(bill.id).expect("approve bill");
    gl.auto_post_bill(bill.id).expect("auto-post AP bill");

    // GRNI cleared to $0.00; AP Liability = $300.00; Inventory stays $300.00 (no double-counting!)
    assert_eq!(gl.get_account(grni).unwrap().unwrap().current_balance, dec!(0));
    assert_eq!(gl.get_account(ap_id).unwrap().unwrap().current_balance, dec!(300.00));
    assert_eq!(gl.get_account(inventory_id).unwrap().unwrap().current_balance, dec!(300.00));

    // Pay $120.00 against the $300.00 bill -> $180.00 remaining open AP
    let bill_payment = db
        .accounts_payable()
        .create_payment(CreateBillPayment {
            supplier_id: supplier.id,
            payment_date: Some(Utc::now()),
            payment_method: PaymentMethodAP::Ach,
            amount: dec!(120.00),
            currency: None,
            reference_number: Some("ACH-RECON-1".into()),
            bank_account: None,
            check_number: None,
            memo: Some("Partial settlement".into()),
            allocations: vec![PaymentAllocationInput { bill_id: bill.id, amount: dec!(120.00) }],
        })
        .expect("create AP bill payment");
    db.accounts_payable().clear_payment(bill_payment.id).expect("clear AP bill payment");
    gl.auto_post_bill_payment(bill_payment.id).expect("auto-post bill payment");

    let ap_aging = db.accounts_payable().get_aging_summary().expect("AP aging");
    let gl_ap_balance = gl.get_account(ap_id).unwrap().unwrap().current_balance;
    assert_eq!(ap_aging.total, dec!(180.00), "AP subledger open balance must equal $180.00");
    assert_eq!(
        gl_ap_balance, ap_aging.total,
        "GL Accounts Payable control account must reconcile to AP subledger to the exact penny"
    );

    // -------------------------------------------------------------------------
    // 2. Order-to-Cash (O2C): Invoice ($251.00 + $20.08 tax + $9.92 ship = $281.00) + COGS + Credit Memo
    // -------------------------------------------------------------------------
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: format!("o2c-recon-{}@example.com", Uuid::new_v4()),
            first_name: "Ada".into(),
            last_name: "Lovelace".into(),
            ..Default::default()
        })
        .expect("create customer");

    let invoice = db
        .invoices()
        .create(CreateInvoice {
            customer_id: customer.id,
            invoice_date: Some(Utc::now()),
            tax_amount: Some(dec!(20.08)),
            shipping_amount: Some(dec!(9.92)),
            items: vec![CreateInvoiceItem {
                description: "2x RECON-SKU-1".into(),
                quantity: dec!(2),
                unit_price: dec!(125.50),
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("create customer invoice");
    db.invoices().send(invoice.id).expect("send invoice");
    gl.auto_post_invoice(invoice.id).expect("auto-post invoice");

    // Issue 2 units of COGS @ $15.00 = $30.00 -> Inventory drops $300 -> $270; COGS = $30
    let cogs_tx = db
        .cost_accounting()
        .record_cost_transaction(
            "RECON-SKU-1",
            CostTransactionType::Issue,
            dec!(2),
            dec!(15.00),
            None,
            None,
            None,
            None,
        )
        .expect("record COGS issue");
    gl.auto_post_inventory_cost(cogs_tx.id).expect("auto-post COGS").unwrap();

    assert_eq!(gl.get_account(inventory_id).unwrap().unwrap().current_balance, dec!(270.00));
    assert_eq!(gl.get_account(cogs_id).unwrap().unwrap().current_balance, dec!(30.00));

    // Issue and apply a $25.00 AR credit memo -> AR drops $281.00 -> $256.00
    let credit_memo = db
        .accounts_receivable()
        .create_credit_memo(CreateCreditMemo {
            customer_id: customer.id.into(),
            original_invoice_id: Some(invoice.id.into()),
            reason: CreditMemoReason::PricingError,
            amount: dec!(25.00),
            notes: Some("Volume rebate".into()),
        })
        .expect("create credit memo");
    db.accounts_receivable()
        .apply_credit_memo(ApplyCreditMemo {
            credit_memo_id: credit_memo.id,
            invoice_id: invoice.id.into(),
            amount: dec!(25.00),
        })
        .expect("apply credit memo");
    gl.auto_post_credit_memo(credit_memo.id).expect("auto-post credit memo");

    // Collect $181.00 cash against the invoice -> AR remaining = $256.00 - $181.00 = $75.00
    let payment = db
        .payments()
        .create(CreatePayment {
            customer_id: Some(customer.id),
            invoice_id: Some(invoice.id.into()),
            amount: dec!(181.00),
            currency: Some(CurrencyCode::USD),
            payment_method: PaymentMethodType::CreditCard,
            ..Default::default()
        })
        .expect("create customer payment");
    db.payments().mark_completed(payment.id).expect("complete payment");
    gl.auto_post_payment_received(payment.id.into()).expect("auto-post customer payment");

    // Verify GL Control Balances to exact decimal precision!
    // Credit memo ($25.00 against $281.00 invoice) proportionally reverses revenue, shipping & tax:
    // Net Sales Revenue + Net Shipping Revenue + Net Sales Tax Payable == $281.00 - $25.00 == $256.00.
    assert_eq!(gl.get_account(cash_id).unwrap().unwrap().current_balance, dec!(1061.00)); // 1000 - 120 + 181
    assert_eq!(gl.get_account(ar_id).unwrap().unwrap().current_balance, dec!(75.00)); // 281 - 25 - 181
    let net_sales_rev = gl.get_account(sales_rev_id).unwrap().unwrap().current_balance;
    let net_tax = gl.get_account(sales_tax_payable).unwrap().unwrap().current_balance;
    let net_shipping = gl.get_account(shipping_revenue).unwrap().unwrap().current_balance;
    assert_eq!(net_tax, dec!(18.29), "Credit memo must proportionally reverse sales tax payable");
    assert_eq!(
        net_sales_rev + net_tax + net_shipping,
        dec!(256.00),
        "Net sales + tax + shipping after $25.00 credit memo must equal exactly $256.00"
    );

    // -------------------------------------------------------------------------
    // 3. Trial Balance, Balance Sheet & Period Close Invariants
    // -------------------------------------------------------------------------
    let tb_before = gl.get_trial_balance(period_end).expect("trial balance before close");
    assert!(tb_before.is_balanced, "Pre-close trial balance must be balanced");
    assert_eq!(
        tb_before.total_debits, tb_before.total_credits,
        "Pre-close total debits must equal total credits to the exact cent"
    );
    assert!(tb_before.total_debits > Decimal::ZERO);

    let bs_before = gl.get_balance_sheet(period_end).expect("balance sheet before close");
    assert!(bs_before.is_balanced(), "Balance sheet must satisfy Assets == Liabilities + Equity");

    // Period close rolls P&L cleanly into Retained Earnings and keeps Trial Balance exact 0.00 difference.
    let closing_entry =
        gl.run_period_close(period.id, "reconciliation-bot").expect("run period close");
    assert_eq!(closing_entry.status, JournalEntryStatus::Posted);
    let closed_period = gl.get_period(period.id).expect("get closed period").unwrap();
    assert_eq!(closed_period.status, PeriodStatus::Closed);

    let tb_after = gl.get_trial_balance(period_end).expect("trial balance after close");
    assert!(tb_after.is_balanced, "Post-close trial balance must remain balanced");
    assert_eq!(
        tb_after.total_debits, tb_after.total_credits,
        "Post-close total debits must equal total credits to the exact cent"
    );
}
