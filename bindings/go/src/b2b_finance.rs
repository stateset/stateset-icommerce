//! B2B Accounts, Finance (AP/AR/ASC 606 Revenue Recognition), and Fraud Detection
//! exact-decimal C FFI bindings for Go.
//!
//! All monetary amounts cross the FFI boundary as exact base-10 decimal strings
//! (never floating-point). Symbol namespaces (`stateset_payables_*`,
//! `stateset_receivables_*`, `stateset_company_*`, `stateset_fraud_*`,
//! `stateset_revrec_*`) are intentionally disjoint from legacy `v1.x` exports
//! in `lib.rs` to preserve strict C ABI compatibility.

use super::finance_tax::{
    bool_result, optional_json_result, parse_date_cstr, parse_decimal_str, parse_json,
    parse_json_or_default, parse_uuid, unit_result,
};
use super::*;
use crate::kernel::json_result;
use stateset_core::{
    ApplyCreditMemo, ApplyPaymentToInvoices, ArAgingFilter, BillFilter, BillPaymentFilter,
    CollectionActivityFilter, CollectionStatus, CompanyFilter, CompanyId, ContactId, CreateBill,
    CreateBillItem, CreateBillPayment, CreateCollectionActivity, CreateCompany, CreateContact,
    CreateCreditMemo, CreateFraudAssessment, CreateFraudRule, CreatePaymentRun,
    CreateRevenueContract, CreateWriteOff, CreditMemoFilter, DunningLetterType,
    FraudAssessmentFilter, FraudDecision, FraudRuleFilter, FraudRuleId, GenerateStatementRequest,
    OrderId, PayBill, PaymentRunFilter, RevenueContractFilter, UpdateBill, UpdateCompany,
    UpdateFraudRule, UpdateRevenueContract, WriteOffFilter,
};
use std::str::FromStr;

fn parse_uuid_list(raw: *const c_char, label: &str) -> Result<Vec<uuid::Uuid>, String> {
    let items: Vec<String> = parse_json(raw, label)?;
    items
        .into_iter()
        .map(|text| {
            uuid::Uuid::parse_str(text.trim())
                .map_err(|e| format!("Invalid {label} UUID '{text}': {e}"))
        })
        .collect()
}

// =============================================================================
// Accounts Payable API (Exact-Decimal)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_create_bill(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateBill = parse_json(input_json, "create bill")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().create_bill(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_get_bill(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "bill id")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().get_bill(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_get_bill_by_number(
    handle: *mut CommerceHandle,
    number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let number = cstr_to_string(number).ok_or_else(|| "Missing bill number".to_string())?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().get_bill_by_number(&number).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_update_bill(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "bill id")?;
        let input: UpdateBill = parse_json(input_json, "update bill")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().update_bill(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_list_bills(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: BillFilter = parse_json_or_default(filter_json, "bill filter")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().list_bills(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_delete_bill(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    let result = (|| {
        let id = parse_uuid(id, "bill id")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().delete_bill(id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_approve_bill(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "bill id")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().approve_bill(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_approve_bill_as(
    handle: *mut CommerceHandle,
    id: *const c_char,
    actor: *const c_char,
    override_reason: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "bill id")?;
        let actor = cstr_to_string(actor).ok_or_else(|| "Missing actor".to_string())?;
        let reason = cstr_to_opt_string(override_reason).filter(|s| !s.trim().is_empty());
        use_handle(handle, |commerce| {
            commerce
                .accounts_payable()
                .approve_bill_as(id, &actor, reason.as_deref())
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_approve_bill_with_override(
    handle: *mut CommerceHandle,
    id: *const c_char,
    reason: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "bill id")?;
        let reason = cstr_to_string(reason).ok_or_else(|| "Missing override reason".to_string())?;
        use_handle(handle, |commerce| {
            commerce
                .accounts_payable()
                .approve_bill_with_override(id, &reason)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_cancel_bill(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "bill id")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().cancel_bill(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_dispute_bill(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "bill id")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().dispute_bill(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_resolve_bill_dispute(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "bill id")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().resolve_bill_dispute(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_get_bill_items(
    handle: *mut CommerceHandle,
    bill_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let bill_id = parse_uuid(bill_id, "bill id")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().get_bill_items(bill_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_add_bill_item(
    handle: *mut CommerceHandle,
    bill_id: *const c_char,
    item_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let bill_id = parse_uuid(bill_id, "bill id")?;
        let item: CreateBillItem = parse_json(item_json, "bill item")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().add_bill_item(bill_id, item).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_remove_bill_item(
    handle: *mut CommerceHandle,
    item_id: *const c_char,
) -> c_int {
    let result = (|| {
        let item_id = parse_uuid(item_id, "bill item id")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().remove_bill_item(item_id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_count_bills(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: BillFilter = parse_json_or_default(filter_json, "bill filter")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().count_bills(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_get_overdue_bills(handle: *mut CommerceHandle) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.accounts_payable().get_overdue_bills().map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_get_bills_due_soon(
    handle: *mut CommerceHandle,
    days: c_int,
) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.accounts_payable().get_bills_due_soon(days).map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_three_way_match(
    handle: *mut CommerceHandle,
    bill_id: *const c_char,
    tolerance_percent: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let bill_id = parse_uuid(bill_id, "bill id")?;
        let tolerance = match cstr_to_opt_string(tolerance_percent) {
            Some(text) if !text.trim().is_empty() => {
                Some(parse_decimal_str(&text, "tolerance_percent")?)
            }
            _ => None,
        };
        use_handle(handle, |commerce| {
            commerce
                .accounts_payable()
                .three_way_match(bill_id, tolerance)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_create_payment(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateBillPayment = parse_json(input_json, "create AP payment")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().create_payment(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_get_payment(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "payment id")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().get_payment(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_get_payment_by_number(
    handle: *mut CommerceHandle,
    number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let number = cstr_to_string(number).ok_or_else(|| "Missing payment number".to_string())?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().get_payment_by_number(&number).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_list_payments(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: BillPaymentFilter = parse_json_or_default(filter_json, "AP payment filter")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().list_payments(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_void_payment(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "payment id")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().void_payment(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_clear_payment(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "payment id")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().clear_payment(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_get_payment_allocations(
    handle: *mut CommerceHandle,
    payment_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let payment_id = parse_uuid(payment_id, "payment id")?;
        use_handle(handle, |commerce| {
            commerce
                .accounts_payable()
                .get_payment_allocations(payment_id)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_get_payments_for_bill(
    handle: *mut CommerceHandle,
    bill_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let bill_id = parse_uuid(bill_id, "bill id")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().get_payments_for_bill(bill_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_count_payments(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: BillPaymentFilter = parse_json_or_default(filter_json, "AP payment filter")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().count_payments(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_pay_bill(
    handle: *mut CommerceHandle,
    bill_id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let bill_id = parse_uuid(bill_id, "bill id")?;
        let input: PayBill = parse_json(input_json, "pay bill")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().pay_bill(bill_id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_create_payment_run(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreatePaymentRun = parse_json(input_json, "create payment run")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().create_payment_run(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_get_payment_run(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "payment run id")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().get_payment_run(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_list_payment_runs(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: PaymentRunFilter = parse_json_or_default(filter_json, "payment run filter")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().list_payment_runs(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_approve_payment_run(
    handle: *mut CommerceHandle,
    id: *const c_char,
    approved_by: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "payment run id")?;
        let approved_by =
            cstr_to_string(approved_by).ok_or_else(|| "Missing approved_by".to_string())?;
        use_handle(handle, |commerce| {
            commerce
                .accounts_payable()
                .approve_payment_run(id, &approved_by)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_process_payment_run(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "payment run id")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().process_payment_run(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_cancel_payment_run(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "payment run id")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().cancel_payment_run(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_get_payment_run_bills(
    handle: *mut CommerceHandle,
    run_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let run_id = parse_uuid(run_id, "payment run id")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().get_payment_run_bills(run_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_get_aging_summary(handle: *mut CommerceHandle) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.accounts_payable().get_aging_summary().map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_get_supplier_summary(
    handle: *mut CommerceHandle,
    supplier_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let supplier_id = parse_uuid(supplier_id, "supplier id")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().get_supplier_summary(supplier_id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_get_total_outstanding(
    handle: *mut CommerceHandle,
) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce
            .accounts_payable()
            .get_total_outstanding()
            .map(|d| d.to_string())
            .map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_create_bills_batch(
    handle: *mut CommerceHandle,
    inputs_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let inputs: Vec<CreateBill> = parse_json(inputs_json, "create bills batch")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().create_bills_batch(inputs).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payables_get_bills_batch(
    handle: *mut CommerceHandle,
    ids_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let ids = parse_uuid_list(ids_json, "bill ids")?;
        use_handle(handle, |commerce| {
            commerce.accounts_payable().get_bills_batch(ids).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

// =============================================================================
// Accounts Receivable API (Exact-Decimal)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_get_aging_summary(
    handle: *mut CommerceHandle,
) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.accounts_receivable().get_aging_summary().map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_get_customer_aging(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = parse_uuid(customer_id, "customer id")?;
        use_handle(handle, |commerce| {
            commerce
                .accounts_receivable()
                .get_customer_aging(customer_id)
                .map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_get_aging_report(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: ArAgingFilter = parse_json_or_default(filter_json, "AR aging filter")?;
        use_handle(handle, |commerce| {
            commerce.accounts_receivable().get_aging_report(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_log_collection_activity(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateCollectionActivity = parse_json(input_json, "create collection activity")?;
        use_handle(handle, |commerce| {
            commerce.accounts_receivable().log_collection_activity(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_list_collection_activities(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: CollectionActivityFilter =
            parse_json_or_default(filter_json, "collection activity filter")?;
        use_handle(handle, |commerce| {
            commerce
                .accounts_receivable()
                .list_collection_activities(filter)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_update_collection_status(
    handle: *mut CommerceHandle,
    invoice_id: *const c_char,
    status: *const c_char,
) -> c_int {
    let result = (|| {
        let invoice_id = parse_uuid(invoice_id, "invoice id")?;
        let status_str =
            cstr_to_string(status).ok_or_else(|| "Missing collection status".to_string())?;
        let status = CollectionStatus::from_str(status_str.trim())
            .map_err(|e| format!("Invalid collection status '{status_str}': {e}"))?;
        use_handle(handle, |commerce| {
            commerce
                .accounts_receivable()
                .update_collection_status(invoice_id, status)
                .map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_get_invoices_due_for_dunning(
    handle: *mut CommerceHandle,
) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.accounts_receivable().get_invoices_due_for_dunning().map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_send_dunning_letter(
    handle: *mut CommerceHandle,
    invoice_id: *const c_char,
    letter_type: *const c_char,
    sent_by: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let invoice_id = parse_uuid(invoice_id, "invoice id")?;
        let letter_str =
            cstr_to_string(letter_type).ok_or_else(|| "Missing dunning letter type".to_string())?;
        let letter = DunningLetterType::from_str(letter_str.trim())
            .map_err(|e| format!("Invalid dunning letter type '{letter_str}': {e}"))?;
        let sent_by = cstr_to_opt_string(sent_by).filter(|s| !s.trim().is_empty());
        use_handle(handle, |commerce| {
            commerce
                .accounts_receivable()
                .send_dunning_letter(invoice_id, letter, sent_by.as_deref())
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_create_write_off(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateWriteOff = parse_json(input_json, "create write-off")?;
        use_handle(handle, |commerce| {
            commerce.accounts_receivable().create_write_off(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_get_write_off(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "write-off id")?;
        use_handle(handle, |commerce| {
            commerce.accounts_receivable().get_write_off(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_list_write_offs(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: WriteOffFilter = parse_json_or_default(filter_json, "write-off filter")?;
        use_handle(handle, |commerce| {
            commerce.accounts_receivable().list_write_offs(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_reverse_write_off(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "write-off id")?;
        use_handle(handle, |commerce| {
            commerce.accounts_receivable().reverse_write_off(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_create_credit_memo(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateCreditMemo = parse_json(input_json, "create credit memo")?;
        use_handle(handle, |commerce| {
            commerce.accounts_receivable().create_credit_memo(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_get_credit_memo(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "credit memo id")?;
        use_handle(handle, |commerce| {
            commerce.accounts_receivable().get_credit_memo(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_get_credit_memo_by_number(
    handle: *mut CommerceHandle,
    number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let number =
            cstr_to_string(number).ok_or_else(|| "Missing credit memo number".to_string())?;
        use_handle(handle, |commerce| {
            commerce
                .accounts_receivable()
                .get_credit_memo_by_number(&number)
                .map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_list_credit_memos(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: CreditMemoFilter = parse_json_or_default(filter_json, "credit memo filter")?;
        use_handle(handle, |commerce| {
            commerce.accounts_receivable().list_credit_memos(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_apply_credit_memo(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: ApplyCreditMemo = parse_json(input_json, "apply credit memo")?;
        use_handle(handle, |commerce| {
            commerce.accounts_receivable().apply_credit_memo(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_void_credit_memo(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "credit memo id")?;
        use_handle(handle, |commerce| {
            commerce.accounts_receivable().void_credit_memo(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_get_unapplied_credits(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = parse_uuid(customer_id, "customer id")?;
        use_handle(handle, |commerce| {
            commerce
                .accounts_receivable()
                .get_unapplied_credits(customer_id)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_apply_payment_to_invoices(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: ApplyPaymentToInvoices = parse_json(input_json, "apply payment to invoices")?;
        use_handle(handle, |commerce| {
            commerce
                .accounts_receivable()
                .apply_payment_to_invoices(input)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_get_payment_applications(
    handle: *mut CommerceHandle,
    payment_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let payment_id = parse_uuid(payment_id, "payment id")?;
        use_handle(handle, |commerce| {
            commerce
                .accounts_receivable()
                .get_payment_applications(payment_id)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_unapply_payment(
    handle: *mut CommerceHandle,
    application_id: *const c_char,
) -> c_int {
    let result = (|| {
        let application_id = parse_uuid(application_id, "application id")?;
        use_handle(handle, |commerce| {
            commerce
                .accounts_receivable()
                .unapply_payment(application_id)
                .map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_get_customer_summary(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = parse_uuid(customer_id, "customer id")?;
        use_handle(handle, |commerce| {
            commerce
                .accounts_receivable()
                .get_customer_summary(customer_id)
                .map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_generate_statement(
    handle: *mut CommerceHandle,
    request_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let request: GenerateStatementRequest = parse_json(request_json, "generate statement")?;
        use_handle(handle, |commerce| {
            commerce.accounts_receivable().generate_statement(request).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_get_total_outstanding(
    handle: *mut CommerceHandle,
) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce
            .accounts_receivable()
            .get_total_outstanding()
            .map(|d| d.to_string())
            .map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_get_dso(
    handle: *mut CommerceHandle,
    days: c_int,
) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce
            .accounts_receivable()
            .get_dso(days)
            .map(|d| d.to_string())
            .map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_get_average_days_to_pay(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = parse_uuid(customer_id, "customer id")?;
        use_handle(handle, |commerce| {
            commerce
                .accounts_receivable()
                .get_average_days_to_pay(customer_id)
                .map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_receivables_get_customers_batch(
    handle: *mut CommerceHandle,
    ids_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let ids = parse_uuid_list(ids_json, "customer ids")?;
        use_handle(handle, |commerce| {
            commerce.accounts_receivable().get_customers_batch(ids).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

// =============================================================================
// B2B Companies API
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_company_is_supported(handle: *mut CommerceHandle) -> c_int {
    let result = use_handle(handle, |commerce| Ok(commerce.companies().is_supported()));
    bool_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_company_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateCompany = parse_json(input_json, "create company")?;
        use_handle(handle, |commerce| commerce.companies().create(input).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_company_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = CompanyId::from_uuid(parse_uuid(id, "company id")?);
        use_handle(handle, |commerce| commerce.companies().get(id).map_err(|e| e.to_string()))
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_company_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = CompanyId::from_uuid(parse_uuid(id, "company id")?);
        let input: UpdateCompany = parse_json(input_json, "update company")?;
        use_handle(handle, |commerce| {
            commerce.companies().update(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_company_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: CompanyFilter = parse_json_or_default(filter_json, "company filter")?;
        use_handle(handle, |commerce| commerce.companies().list(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_company_delete(handle: *mut CommerceHandle, id: *const c_char) -> c_int {
    let result = (|| {
        let id = CompanyId::from_uuid(parse_uuid(id, "company id")?);
        use_handle(handle, |commerce| commerce.companies().delete(id).map_err(|e| e.to_string()))
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_company_list_addresses(
    handle: *mut CommerceHandle,
    company_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = CompanyId::from_uuid(parse_uuid(company_id, "company id")?);
        use_handle(handle, |commerce| {
            commerce.companies().list_addresses(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_company_list_price_overrides(
    handle: *mut CommerceHandle,
    company_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = CompanyId::from_uuid(parse_uuid(company_id, "company id")?);
        use_handle(handle, |commerce| {
            commerce.companies().list_price_overrides(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_company_create_contact(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateContact = parse_json(input_json, "create contact")?;
        use_handle(handle, |commerce| {
            commerce.companies().create_contact(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_company_get_contact(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ContactId::from_uuid(parse_uuid(id, "contact id")?);
        use_handle(handle, |commerce| {
            commerce.companies().get_contact(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_company_list_contacts(
    handle: *mut CommerceHandle,
    company_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = CompanyId::from_uuid(parse_uuid(company_id, "company id")?);
        use_handle(handle, |commerce| {
            commerce.companies().list_contacts(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

// =============================================================================
// Fraud Detection & Risk API
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fraud_is_supported(handle: *mut CommerceHandle) -> c_int {
    let result = use_handle(handle, |commerce| Ok(commerce.fraud().is_supported()));
    bool_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fraud_create_assessment(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateFraudAssessment = parse_json(input_json, "create fraud assessment")?;
        use_handle(handle, |commerce| {
            commerce.fraud().create_assessment(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fraud_get_assessment(
    handle: *mut CommerceHandle,
    order_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let order_id = OrderId::from_uuid(parse_uuid(order_id, "order id")?);
        use_handle(handle, |commerce| {
            commerce.fraud().get_assessment(order_id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fraud_list_assessments(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: FraudAssessmentFilter =
            parse_json_or_default(filter_json, "fraud assessment filter")?;
        use_handle(handle, |commerce| {
            commerce.fraud().list_assessments(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fraud_review_assessment(
    handle: *mut CommerceHandle,
    order_id: *const c_char,
    decision: *const c_char,
    reviewer: *const c_char,
    notes: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let order_id = OrderId::from_uuid(parse_uuid(order_id, "order id")?);
        let decision_str =
            cstr_to_string(decision).ok_or_else(|| "Missing fraud decision".to_string())?;
        let decision = FraudDecision::from_str(decision_str.trim())
            .map_err(|e| format!("Invalid fraud decision '{decision_str}': {e}"))?;
        let reviewer = cstr_to_string(reviewer).ok_or_else(|| "Missing reviewer".to_string())?;
        let notes = cstr_to_opt_string(notes).filter(|s| !s.trim().is_empty());
        use_handle(handle, |commerce| {
            commerce
                .fraud()
                .review_assessment(order_id, decision, reviewer, notes)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fraud_create_rule(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateFraudRule = parse_json(input_json, "create fraud rule")?;
        use_handle(handle, |commerce| {
            commerce.fraud().create_rule(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fraud_get_rule(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = FraudRuleId::from_uuid(parse_uuid(id, "fraud rule id")?);
        use_handle(handle, |commerce| commerce.fraud().get_rule(id).map_err(|e| e.to_string()))
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fraud_update_rule(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = FraudRuleId::from_uuid(parse_uuid(id, "fraud rule id")?);
        let input: UpdateFraudRule = parse_json(input_json, "update fraud rule")?;
        use_handle(handle, |commerce| {
            commerce.fraud().update_rule(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fraud_list_rules(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: FraudRuleFilter = parse_json_or_default(filter_json, "fraud rule filter")?;
        use_handle(handle, |commerce| {
            commerce.fraud().list_rules(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fraud_delete_rule(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    let result = (|| {
        let id = FraudRuleId::from_uuid(parse_uuid(id, "fraud rule id")?);
        use_handle(handle, |commerce| commerce.fraud().delete_rule(id).map_err(|e| e.to_string()))
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fraud_get_active_rules(handle: *mut CommerceHandle) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.fraud().get_active_rules().map_err(|e| e.to_string())
    });
    json_result(result)
}

// =============================================================================
// Revenue Recognition (ASC 606) API (Exact-Decimal)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_revrec_is_supported(handle: *mut CommerceHandle) -> c_int {
    let result = use_handle(handle, |commerce| Ok(commerce.revenue_recognition().is_supported()));
    bool_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_revrec_create_contract(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateRevenueContract = parse_json(input_json, "create revenue contract")?;
        use_handle(handle, |commerce| {
            commerce.revenue_recognition().create_contract(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_revrec_get_contract(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "revenue contract id")?;
        use_handle(handle, |commerce| {
            commerce.revenue_recognition().get_contract(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_revrec_list_contracts(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: RevenueContractFilter =
            parse_json_or_default(filter_json, "revenue contract filter")?;
        use_handle(handle, |commerce| {
            commerce.revenue_recognition().list_contracts(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_revrec_update_contract(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "revenue contract id")?;
        let input: UpdateRevenueContract = parse_json(input_json, "update revenue contract")?;
        use_handle(handle, |commerce| {
            commerce.revenue_recognition().update_contract(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_revrec_list_obligations(
    handle: *mut CommerceHandle,
    contract_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let contract_id = parse_uuid(contract_id, "revenue contract id")?;
        use_handle(handle, |commerce| {
            commerce.revenue_recognition().list_obligations(contract_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_revrec_generate_schedule(
    handle: *mut CommerceHandle,
    obligation_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let obligation_id = parse_uuid(obligation_id, "obligation id")?;
        use_handle(handle, |commerce| {
            commerce
                .revenue_recognition()
                .generate_schedule(obligation_id)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_revrec_get_schedule(
    handle: *mut CommerceHandle,
    obligation_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let obligation_id = parse_uuid(obligation_id, "obligation id")?;
        use_handle(handle, |commerce| {
            commerce.revenue_recognition().get_schedule(obligation_id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_revrec_recognize_period(
    handle: *mut CommerceHandle,
    obligation_id: *const c_char,
    through_date: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let obligation_id = parse_uuid(obligation_id, "obligation id")?;
        let through = parse_date_cstr(through_date, "through date")?;
        use_handle(handle, |commerce| {
            commerce
                .revenue_recognition()
                .recognize_period(obligation_id, through)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}
