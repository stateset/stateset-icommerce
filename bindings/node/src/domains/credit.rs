//! Credit Management API.
//!
//! Split out of the former single-file binding; shares helpers and sibling
//! types through `use super::*`.

#![allow(clippy::wildcard_imports)]

use super::*;

// ============================================================================
// Credit Management API
// ============================================================================

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateCreditAccountInput {
    pub customer_id: String,
    pub credit_limit: String,
    pub payment_terms: Option<String>,
    pub notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreditAccountOutput {
    pub id: String,
    pub customer_id: String,
    /// Exact decimal string.
    pub credit_limit: String,
    /// Exact base-10 credit limit, straight from the engine's `Decimal`. Prefer this field for money.
    pub credit_limit_exact: String,
    /// Exact decimal string.
    pub credit_used: String,
    /// Exact base-10 credit used, straight from the engine's `Decimal`. Prefer this field for money.
    pub credit_used_exact: String,
    /// Exact decimal string.
    pub credit_available: String,
    /// Exact base-10 credit available, straight from the engine's `Decimal`. Prefer this field for money.
    pub credit_available_exact: String,
    #[napi(ts_type = "CreditAccountStatus")]
    pub status: String,
    pub payment_terms: Option<String>,
}

impl TryFrom<stateset_core::CreditAccount> for CreditAccountOutput {
    type Error = Error;

    fn try_from(c: stateset_core::CreditAccount) -> Result<Self> {
        let credit_limit = c.credit_limit.to_string();
        let credit_limit_exact = credit_limit.clone();
        let credit_used = c.current_balance.to_string();
        let credit_used_exact = credit_used.clone();
        let credit_available = c.available_credit.to_string();
        let credit_available_exact = credit_available.clone();
        Ok(Self {
            id: c.id.to_string(),
            customer_id: c.customer_id.to_string(),
            credit_limit,
            credit_limit_exact,
            credit_used,
            credit_used_exact,
            credit_available,
            credit_available_exact,
            status: format!("{:?}", c.status),
            payment_terms: c.payment_terms,
        })
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreditCheckOutput {
    pub approved: bool,
    pub reason: Option<String>,
    /// Exact decimal string.
    pub available_credit: String,
    /// Exact base-10 available credit, straight from the engine's `Decimal`. Prefer this field for money.
    pub available_credit_exact: String,
    pub requires_approval: bool,
}

impl TryFrom<stateset_core::CreditCheckResult> for CreditCheckOutput {
    type Error = Error;

    fn try_from(c: stateset_core::CreditCheckResult) -> Result<Self> {
        let available_credit = c.available_credit.to_string();
        let available_credit_exact = available_credit.clone();
        Ok(Self {
            approved: c.approved,
            reason: c.reason,
            available_credit,
            available_credit_exact,
            requires_approval: c.requires_approval,
        })
    }
}

/// Optional filters for `Credit.listCreditAccounts`. No argument lists all.
#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct CreditAccountFilterInput {
    pub customer_id: Option<String>,
    /// The rendered form (`OnHold`) or the engine's snake_case (`on_hold`).
    #[napi(ts_type = "CreditAccountStatusInput")]
    pub status: Option<String>,
    /// Only accounts whose balance exceeds their limit.
    pub over_limit: Option<bool>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

impl TryFrom<CreditAccountFilterInput> for stateset_core::CreditAccountFilter {
    type Error = Error;

    fn try_from(f: CreditAccountFilterInput) -> Result<Self> {
        Ok(Self {
            customer_id: parse_optional_id::<uuid::Uuid>(f.customer_id, "customer")?
                .map(CustomerId::from),
            status: parse_optional_enum(f.status, "credit account status")?,
            over_limit: f.over_limit,
            limit: f.limit,
            offset: f.offset,
            ..Default::default()
        })
    }
}

#[napi]
pub struct Credit {
    pub(crate) commerce: Handle,
}

#[napi]
impl Credit {
    /// Create a credit account
    #[napi]
    pub async fn create_credit_account(
        &self,
        input: CreateCreditAccountInput,
    ) -> Result<CreditAccountOutput> {
        let commerce = self.commerce.get()?;
        let customer_id = input
            .customer_id
            .parse()
            .map_err(|_| coded(ErrCode::Validation, "Invalid customer UUID"))?;
        let account = commerce
            .credit()
            .create_credit_account(stateset_core::CreateCreditAccount {
                customer_id,
                credit_limit: parse_decimal_str(&input.credit_limit, "credit limit")?,
                payment_terms: input.payment_terms,
                notes: input.notes,
                ..Default::default()
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create credit account", e))?;
        effective_credit_output(&commerce, account)
    }

    /// Get a credit account by ID
    #[napi]
    pub async fn get_credit_account(&self, id: String) -> Result<Option<CreditAccountOutput>> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let account = commerce
            .credit()
            .get_credit_account(uuid.into())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get account", e))?;
        account.map(|account| effective_credit_output(&commerce, account)).transpose()
    }

    /// Get credit account by customer
    #[napi]
    pub async fn get_credit_account_by_customer(
        &self,
        customer_id: String,
    ) -> Result<Option<CreditAccountOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = customer_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let account = commerce
            .credit()
            .get_credit_account_by_customer(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get account", e))?;
        account.map(|account| effective_credit_output(&commerce, account)).transpose()
    }

    /// List credit accounts, optionally filtered and paginated. No argument lists all.
    #[napi]
    pub async fn list_credit_accounts(
        &self,
        filter: Option<CreditAccountFilterInput>,
    ) -> Result<Vec<CreditAccountOutput>> {
        let commerce = self.commerce.get()?;
        let filter: stateset_core::CreditAccountFilter = filter.unwrap_or_default().try_into()?;
        let accounts = commerce
            .credit()
            .list_credit_accounts(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list accounts", e))?;
        accounts.into_iter().map(|account| effective_credit_output(&commerce, account)).collect()
    }

    /// Check credit
    #[napi]
    pub async fn check_credit(
        &self,
        customer_id: String,
        order_amount: String,
    ) -> Result<CreditCheckOutput> {
        let commerce = self.commerce.get()?;
        let uuid = customer_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let result = commerce
            .credit()
            .check_credit(uuid, parse_decimal_str(&order_amount, "order amount")?)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to check credit", e))?;
        convert_output(result)
    }

    /// Adjust credit limit
    #[napi]
    pub async fn adjust_credit_limit(
        &self,
        customer_id: String,
        new_limit: String,
        reason: String,
    ) -> Result<CreditAccountOutput> {
        let commerce = self.commerce.get()?;
        let uuid = customer_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let account = commerce
            .credit()
            .adjust_credit_limit(uuid, parse_decimal_str(&new_limit, "new credit limit")?, &reason)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to adjust limit", e))?;
        effective_credit_output(&commerce, account)
    }

    /// Suspend credit account
    #[napi]
    pub async fn suspend_credit_account(
        &self,
        customer_id: String,
        reason: String,
    ) -> Result<CreditAccountOutput> {
        let commerce = self.commerce.get()?;
        let uuid = customer_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let account = commerce
            .credit()
            .suspend_credit_account(uuid, &reason)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to suspend account", e))?;
        effective_credit_output(&commerce, account)
    }

    /// Reactivate credit account
    #[napi]
    pub async fn reactivate_credit_account(
        &self,
        customer_id: String,
    ) -> Result<CreditAccountOutput> {
        let commerce = self.commerce.get()?;
        let uuid = customer_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let account = commerce
            .credit()
            .reactivate_credit_account(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to reactivate account", e))?;
        effective_credit_output(&commerce, account)
    }

    /// Get over-limit customers
    #[napi]
    pub async fn get_over_limit_customers(&self) -> Result<Vec<CreditAccountOutput>> {
        let commerce = self.commerce.get()?;
        let accounts = commerce
            .credit()
            .get_over_limit_customers()
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get accounts", e))?;
        accounts.into_iter().map(|account| effective_credit_output(&commerce, account)).collect()
    }

    #[napi]
    pub async fn update_credit_account(
        &self,
        id: String,
        input: UpdateCreditAccountInput,
    ) -> Result<CreditAccountOutput> {
        let commerce = self.commerce.get()?;
        let credit_id: stateset_core::CreditId =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid credit account UUID"))?;
        let account = commerce
            .credit()
            .update_credit_account(
                credit_id,
                stateset_core::UpdateCreditAccount {
                    credit_limit: optional_decimal_string(input.credit_limit, "credit limit")?,
                    status: parse_optional_enum(input.status, "credit account status")?,
                    payment_terms: input.payment_terms,
                    risk_rating: parse_optional_enum(input.risk_rating, "risk rating")?,
                    notes: input.notes,
                },
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to update credit account", e))?;
        effective_credit_output(&commerce, account)
    }

    #[napi]
    pub async fn reserve_credit(
        &self,
        customer_id: String,
        order_id: String,
        amount: String,
    ) -> Result<CreditAccountOutput> {
        let commerce = self.commerce.get()?;
        let cust_id: CustomerId =
            customer_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid customer UUID"))?;
        let ord_id: OrderId =
            order_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid order UUID"))?;
        let account = commerce
            .credit()
            .reserve_credit(cust_id, ord_id, parse_decimal_str(&amount, "reserve amount")?)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to reserve credit", e))?;
        effective_credit_output(&commerce, account)
    }

    #[napi]
    pub async fn release_credit_reservation(
        &self,
        customer_id: String,
        order_id: String,
    ) -> Result<CreditAccountOutput> {
        let commerce = self.commerce.get()?;
        let cust_id: CustomerId =
            customer_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid customer UUID"))?;
        let ord_id: OrderId =
            order_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid order UUID"))?;
        let account = commerce
            .credit()
            .release_credit_reservation(cust_id, ord_id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to release credit reservation", e))?;
        effective_credit_output(&commerce, account)
    }

    #[napi]
    pub async fn charge_credit(
        &self,
        customer_id: String,
        order_id: String,
        amount: String,
    ) -> Result<CreditAccountOutput> {
        let commerce = self.commerce.get()?;
        let cust_id: CustomerId =
            customer_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid customer UUID"))?;
        let ord_id: OrderId =
            order_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid order UUID"))?;
        let account = commerce
            .credit()
            .charge_credit(cust_id, ord_id, parse_decimal_str(&amount, "charge amount")?)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to charge credit", e))?;
        effective_credit_output(&commerce, account)
    }

    #[napi]
    pub async fn apply_payment(
        &self,
        customer_id: String,
        amount: String,
        reference_id: Option<String>,
    ) -> Result<CreditAccountOutput> {
        let commerce = self.commerce.get()?;
        let cust_id: CustomerId =
            customer_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid customer UUID"))?;
        let account = commerce
            .credit()
            .apply_payment(
                cust_id,
                parse_decimal_str(&amount, "payment amount")?,
                parse_optional_id(reference_id, "reference")?,
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to apply credit payment", e))?;
        effective_credit_output(&commerce, account)
    }

    #[napi]
    pub async fn place_hold(&self, input: PlaceCreditHoldInput) -> Result<CreditHoldOutput> {
        let commerce = self.commerce.get()?;
        let cust_id: CustomerId = input
            .customer_id
            .parse()
            .map_err(|_| coded(ErrCode::Validation, "Invalid customer UUID"))?;
        let hold = commerce
            .credit()
            .place_hold(stateset_core::PlaceCreditHold {
                customer_id: cust_id,
                order_id: parse_optional_id(input.order_id, "order")?,
                hold_type: parse_credit_enum(&input.hold_type, "credit hold type")?,
                hold_amount: parse_decimal_str(&input.hold_amount, "hold amount")?,
                reason: input.reason,
                placed_by: input.placed_by,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to place credit hold", e))?;
        Ok(hold.into())
    }

    #[napi]
    pub async fn get_hold(&self, id: String) -> Result<Option<CreditHoldOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "credit hold")?;
        let hold = commerce
            .credit()
            .get_hold(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get credit hold", e))?;
        Ok(hold.map(Into::into))
    }

    #[napi]
    pub async fn list_holds(
        &self,
        filter: Option<CreditHoldFilterInput>,
    ) -> Result<Vec<CreditHoldOutput>> {
        let commerce = self.commerce.get()?;
        let f = filter.unwrap_or_default();
        let holds = commerce
            .credit()
            .list_holds(stateset_core::CreditHoldFilter {
                customer_id: parse_optional_id(f.customer_id, "customer")?,
                order_id: parse_optional_id(f.order_id, "order")?,
                hold_type: parse_optional_enum(f.hold_type, "credit hold type")?,
                status: parse_optional_enum(f.status, "credit hold status")?,
                limit: f.limit,
                offset: f.offset,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list credit holds", e))?;
        Ok(holds.into_iter().map(Into::into).collect())
    }

    #[napi]
    pub async fn release_hold(&self, input: ReleaseCreditHoldInput) -> Result<CreditHoldOutput> {
        let commerce = self.commerce.get()?;
        let hold = commerce
            .credit()
            .release_hold(stateset_core::ReleaseCreditHold {
                hold_id: parse_uuid_str(&input.hold_id, "credit hold")?,
                released_by: input.released_by,
                release_notes: input.release_notes,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to release credit hold", e))?;
        Ok(hold.into())
    }

    #[napi]
    pub async fn get_active_holds(&self, customer_id: String) -> Result<Vec<CreditHoldOutput>> {
        let commerce = self.commerce.get()?;
        let cust_id: CustomerId =
            customer_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid customer UUID"))?;
        let holds = commerce
            .credit()
            .get_active_holds(cust_id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get active credit holds", e))?;
        Ok(holds.into_iter().map(Into::into).collect())
    }

    #[napi]
    pub async fn get_holds_for_order(&self, order_id: String) -> Result<Vec<CreditHoldOutput>> {
        let commerce = self.commerce.get()?;
        let ord_id: OrderId =
            order_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid order UUID"))?;
        let holds = commerce
            .credit()
            .get_holds_for_order(ord_id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get credit holds for order", e))?;
        Ok(holds.into_iter().map(Into::into).collect())
    }

    #[napi]
    pub async fn submit_application(
        &self,
        input: SubmitCreditApplicationInput,
    ) -> Result<CreditApplicationOutput> {
        let commerce = self.commerce.get()?;
        let cust_id: CustomerId = input
            .customer_id
            .parse()
            .map_err(|_| coded(ErrCode::Validation, "Invalid customer UUID"))?;
        let app = commerce
            .credit()
            .submit_application(stateset_core::SubmitCreditApplication {
                customer_id: cust_id,
                requested_limit: parse_decimal_str(&input.requested_limit, "requested limit")?,
                business_name: input.business_name,
                tax_id: input.tax_id,
                years_in_business: input.years_in_business,
                annual_revenue: optional_decimal_string(input.annual_revenue, "annual revenue")?,
                bank_reference: input.bank_reference,
                trade_references: input.trade_references,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to submit credit application", e))?;
        Ok(app.into())
    }

    #[napi]
    pub async fn get_application(&self, id: String) -> Result<Option<CreditApplicationOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "credit application")?;
        let app = commerce
            .credit()
            .get_application(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get credit application", e))?;
        Ok(app.map(Into::into))
    }

    #[napi]
    pub async fn list_applications(
        &self,
        filter: Option<CreditApplicationFilterInput>,
    ) -> Result<Vec<CreditApplicationOutput>> {
        let commerce = self.commerce.get()?;
        let f = filter.unwrap_or_default();
        let apps = commerce
            .credit()
            .list_applications(stateset_core::CreditApplicationFilter {
                customer_id: parse_optional_id(f.customer_id, "customer")?,
                status: parse_optional_enum(f.status, "credit application status")?,
                from_date: parse_optional_datetime(f.from_date, "from date")?,
                to_date: parse_optional_datetime(f.to_date, "to date")?,
                limit: f.limit,
                offset: f.offset,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list credit applications", e))?;
        Ok(apps.into_iter().map(Into::into).collect())
    }

    #[napi]
    pub async fn review_application(
        &self,
        input: ReviewCreditApplicationInput,
    ) -> Result<CreditApplicationOutput> {
        let commerce = self.commerce.get()?;
        let app = commerce
            .credit()
            .review_application(stateset_core::ReviewCreditApplication {
                application_id: parse_uuid_str(&input.application_id, "credit application")?,
                approved_limit: optional_decimal_string(input.approved_limit, "approved limit")?,
                status: parse_credit_enum(&input.status, "credit application status")?,
                reviewed_by: input.reviewed_by,
                decision_notes: input.decision_notes,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to review credit application", e))?;
        Ok(app.into())
    }

    #[napi]
    pub async fn withdraw_application(&self, id: String) -> Result<CreditApplicationOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "credit application")?;
        let app = commerce
            .credit()
            .withdraw_application(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to withdraw credit application", e))?;
        Ok(app.into())
    }

    #[napi]
    pub async fn record_transaction(
        &self,
        input: RecordCreditTransactionInput,
    ) -> Result<CreditTransactionOutput> {
        let commerce = self.commerce.get()?;
        let cust_id: CustomerId = input
            .customer_id
            .parse()
            .map_err(|_| coded(ErrCode::Validation, "Invalid customer UUID"))?;
        let tx = commerce
            .credit()
            .record_transaction(stateset_core::RecordCreditTransaction {
                customer_id: cust_id,
                transaction_type: parse_credit_enum(
                    &input.transaction_type,
                    "credit transaction type",
                )?,
                amount: parse_decimal_str(&input.amount, "transaction amount")?,
                reference_type: input.reference_type,
                reference_id: parse_optional_id(input.reference_id, "reference")?,
                notes: input.notes,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to record credit transaction", e))?;
        Ok(tx.into())
    }

    #[napi]
    pub async fn list_transactions(
        &self,
        filter: Option<CreditTransactionFilterInput>,
    ) -> Result<Vec<CreditTransactionOutput>> {
        let commerce = self.commerce.get()?;
        let f = filter.unwrap_or_default();
        let txs = commerce
            .credit()
            .list_transactions(stateset_core::CreditTransactionFilter {
                customer_id: parse_optional_id(f.customer_id, "customer")?,
                transaction_type: parse_optional_enum(
                    f.transaction_type,
                    "credit transaction type",
                )?,
                from_date: parse_optional_datetime(f.from_date, "from date")?,
                to_date: parse_optional_datetime(f.to_date, "to date")?,
                limit: f.limit,
                offset: f.offset,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list credit transactions", e))?;
        Ok(txs.into_iter().map(Into::into).collect())
    }

    #[napi]
    pub async fn get_customer_summary(
        &self,
        customer_id: String,
    ) -> Result<Option<CustomerCreditSummaryOutput>> {
        let commerce = self.commerce.get()?;
        let cust_id: CustomerId =
            customer_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid customer UUID"))?;
        let summary = commerce
            .credit()
            .get_customer_summary(cust_id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get customer credit summary", e))?;
        Ok(summary.map(Into::into))
    }

    #[napi]
    pub async fn get_aging_report(&self) -> Result<Vec<CreditAgingReportEntryOutput>> {
        let commerce = self.commerce.get()?;
        let report = commerce
            .credit()
            .get_aging_report()
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get credit aging report", e))?;
        Ok(report
            .into_iter()
            .map(|(customer_id, bucket)| CreditAgingReportEntryOutput {
                customer_id: customer_id.to_string(),
                current: bucket.current.to_string(),
                days_1_30: bucket.days_1_30.to_string(),
                days_31_60: bucket.days_31_60.to_string(),
                days_61_90: bucket.days_61_90.to_string(),
                days_over_90: bucket.days_over_90.to_string(),
                total: bucket.total.to_string(),
            })
            .collect())
    }
}

fn parse_credit_enum<T: std::str::FromStr>(value: &str, what: &str) -> Result<T> {
    let trimmed = value.trim();
    trimmed
        .parse::<T>()
        .or_else(|_| snake_case_token(trimmed).parse::<T>())
        .map_err(|_| coded(ErrCode::Validation, format!("Invalid {what}: '{value}'")))
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct UpdateCreditAccountInput {
    pub credit_limit: Option<String>,
    #[napi(ts_type = "CreditAccountStatusInput")]
    pub status: Option<String>,
    pub payment_terms: Option<String>,
    pub risk_rating: Option<String>,
    pub notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct PlaceCreditHoldInput {
    pub customer_id: String,
    pub order_id: Option<String>,
    pub hold_type: String,
    pub hold_amount: String,
    pub reason: String,
    pub placed_by: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct CreditHoldFilterInput {
    pub customer_id: Option<String>,
    pub order_id: Option<String>,
    pub hold_type: Option<String>,
    pub status: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct ReleaseCreditHoldInput {
    pub hold_id: String,
    pub released_by: Option<String>,
    pub release_notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct SubmitCreditApplicationInput {
    pub customer_id: String,
    pub requested_limit: String,
    pub business_name: Option<String>,
    pub tax_id: Option<String>,
    pub years_in_business: Option<i32>,
    pub annual_revenue: Option<String>,
    pub bank_reference: Option<String>,
    pub trade_references: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct CreditApplicationFilterInput {
    pub customer_id: Option<String>,
    pub status: Option<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct ReviewCreditApplicationInput {
    pub application_id: String,
    pub approved_limit: Option<String>,
    pub status: String,
    pub reviewed_by: String,
    pub decision_notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct RecordCreditTransactionInput {
    pub customer_id: String,
    pub transaction_type: String,
    pub amount: String,
    pub reference_type: Option<String>,
    pub reference_id: Option<String>,
    pub notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct CreditTransactionFilterInput {
    pub customer_id: Option<String>,
    pub transaction_type: Option<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreditHoldOutput {
    pub id: String,
    pub customer_id: String,
    pub order_id: Option<String>,
    pub hold_type: String,
    pub hold_amount: String,
    pub reason: String,
    pub status: String,
    pub placed_by: Option<String>,
    pub placed_at: String,
    pub released_by: Option<String>,
    pub released_at: Option<String>,
    pub release_notes: Option<String>,
    pub created_at: String,
}

impl From<stateset_core::CreditHold> for CreditHoldOutput {
    fn from(v: stateset_core::CreditHold) -> Self {
        Self {
            id: v.id.to_string(),
            customer_id: v.customer_id.to_string(),
            order_id: v.order_id.map(|id| id.to_string()),
            hold_type: v.hold_type.to_string(),
            hold_amount: v.hold_amount.to_string(),
            reason: v.reason,
            status: v.status.to_string(),
            placed_by: v.placed_by,
            placed_at: v.placed_at.to_rfc3339(),
            released_by: v.released_by,
            released_at: v.released_at.map(|d| d.to_rfc3339()),
            release_notes: v.release_notes,
            created_at: v.created_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreditApplicationOutput {
    pub id: String,
    pub application_number: String,
    pub customer_id: String,
    pub requested_limit: String,
    pub approved_limit: Option<String>,
    pub status: String,
    pub business_name: Option<String>,
    pub tax_id: Option<String>,
    pub years_in_business: Option<i32>,
    pub annual_revenue: Option<String>,
    pub bank_reference: Option<String>,
    pub trade_references: Option<String>,
    pub submitted_at: String,
    pub reviewed_by: Option<String>,
    pub reviewed_at: Option<String>,
    pub decision_notes: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl From<stateset_core::CreditApplication> for CreditApplicationOutput {
    fn from(v: stateset_core::CreditApplication) -> Self {
        Self {
            id: v.id.to_string(),
            application_number: v.application_number,
            customer_id: v.customer_id.to_string(),
            requested_limit: v.requested_limit.to_string(),
            approved_limit: v.approved_limit.map(|d| d.to_string()),
            status: v.status.to_string(),
            business_name: v.business_name,
            tax_id: v.tax_id,
            years_in_business: v.years_in_business,
            annual_revenue: v.annual_revenue.map(|d| d.to_string()),
            bank_reference: v.bank_reference,
            trade_references: v.trade_references,
            submitted_at: v.submitted_at.to_rfc3339(),
            reviewed_by: v.reviewed_by,
            reviewed_at: v.reviewed_at.map(|d| d.to_rfc3339()),
            decision_notes: v.decision_notes,
            created_at: v.created_at.to_rfc3339(),
            updated_at: v.updated_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreditTransactionOutput {
    pub id: String,
    pub customer_id: String,
    pub transaction_type: String,
    pub amount: String,
    pub running_balance: String,
    pub reference_type: Option<String>,
    pub reference_id: Option<String>,
    pub notes: Option<String>,
    pub created_at: String,
}

impl From<stateset_core::CreditTransaction> for CreditTransactionOutput {
    fn from(v: stateset_core::CreditTransaction) -> Self {
        Self {
            id: v.id.to_string(),
            customer_id: v.customer_id.to_string(),
            transaction_type: v.transaction_type.to_string(),
            amount: v.amount.to_string(),
            running_balance: v.running_balance.to_string(),
            reference_type: v.reference_type,
            reference_id: v.reference_id.map(|id| id.to_string()),
            notes: v.notes,
            created_at: v.created_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CustomerCreditSummaryOutput {
    pub customer_id: String,
    pub credit_limit: String,
    pub current_balance: String,
    pub available_credit: String,
    pub oldest_due_date: Option<String>,
    pub days_past_due: i32,
    pub hold_count: i32,
}

impl From<stateset_core::CustomerCreditSummary> for CustomerCreditSummaryOutput {
    fn from(v: stateset_core::CustomerCreditSummary) -> Self {
        Self {
            customer_id: v.customer_id.to_string(),
            credit_limit: v.credit_limit.to_string(),
            current_balance: v.current_balance.to_string(),
            available_credit: v.available_credit.to_string(),
            oldest_due_date: v.oldest_due_date.map(|d| d.to_rfc3339()),
            days_past_due: v.days_past_due,
            hold_count: v.hold_count,
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreditAgingReportEntryOutput {
    pub customer_id: String,
    pub current: String,
    pub days_1_30: String,
    pub days_31_60: String,
    pub days_61_90: String,
    pub days_over_90: String,
    pub total: String,
}

fn effective_credit_output(
    commerce: &stateset_embedded::Commerce,
    mut account: stateset_core::CreditAccount,
) -> Result<CreditAccountOutput> {
    account.available_credit = commerce
        .credit()
        .check_credit(account.customer_id, Decimal::ZERO)
        .map_err(|e| wrap(ErrCode::Internal, "Failed to calculate credit exposure", e))?
        .available_credit;
    convert_output(account)
}
