//! External tax calculation & commit providers (Stripe Tax, Avalara `AvaTax`, Mock).
//!
//! Mirrors [`crate::payment_providers`] and [`crate::shipment_providers`]:
//! - Exact `Decimal` amounts end-to-end (never floating-point money).
//! - Synchronous trait so single-process embedded callers pay zero async overhead.
//! - Secrets never live here: callers pass API credentials loaded from their
//!   own environment or secret store.
//! - [`MockTaxProvider`] gives deterministic offline calculations for unit tests,
//!   demos, and CI without network access.

use rust_decimal::Decimal;
use stateset_core::{CommerceError, ProductTaxCategory, Result, TaxAddress};

#[cfg(feature = "events")]
use serde::Deserialize;

/// One line item submitted to an external tax engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxQuoteLine {
    /// Stable line identifier (e.g. cart item ID or SKU).
    pub id: String,
    /// Exact quantity.
    pub quantity: Decimal,
    /// Unit price in major currency units (e.g. `29.99`).
    pub unit_price: Decimal,
    /// Product tax category (maps to provider tax codes).
    pub tax_category: ProductTaxCategory,
    /// Optional provider-specific tax code override (e.g. Stripe `txcd_99999999` or Avalara `P0000000`).
    pub tax_code: Option<String>,
}

/// Request payload for quoting or committing tax with an upstream tax provider.
#[derive(Debug, Clone)]
pub struct TaxQuoteRequest {
    /// ISO 4217 currency code (e.g. `"USD"`, `"EUR"`).
    pub currency: String,
    /// Ship-to / destination address.
    pub shipping_address: TaxAddress,
    /// Optional origin / ship-from address.
    pub origin_address: Option<TaxAddress>,
    /// Taxable line items.
    pub line_items: Vec<TaxQuoteLine>,
    /// Optional shipping charge in major currency units.
    pub shipping_amount: Decimal,
    /// Optional customer reference / exemption code.
    pub customer_reference: Option<String>,
    /// Optional idempotency / document code for commit calls.
    pub reference_id: Option<String>,
}

/// One jurisdiction tax component returned by the provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxJurisdictionBreakdown {
    /// Jurisdiction code or label (e.g. `"US-CA"`, `"DE-VAT"`).
    pub jurisdiction: String,
    /// Human-readable tax name (e.g. `"California State Sales Tax"`).
    pub name: String,
    /// Rate as a decimal fraction (e.g. `0.0825` for 8.25%).
    pub rate: Decimal,
    /// Tax collected for this jurisdiction in major currency units.
    pub amount: Decimal,
}

/// Authoritative quote returned by a [`TaxProvider`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxQuoteResult {
    /// Provider name (`"stripe_tax"`, `"avalara"`, `"mock"`).
    pub provider: String,
    /// Provider-assigned calculation / transaction identifier.
    pub calculation_id: String,
    /// Currency code echoed back.
    pub currency: String,
    /// Primary jurisdiction summary (e.g. `"US-CA"`).
    pub jurisdiction: String,
    /// Merchandise + shipping subtotal before tax.
    pub subtotal: Decimal,
    /// Total exact tax collected.
    pub total_tax: Decimal,
    /// Total including tax.
    pub total: Decimal,
    /// Effective tax rate in basis points (e.g. `825` = 8.25%).
    pub effective_rate_bps: u32,
    /// Per-jurisdiction breakdown.
    pub breakdown: Vec<TaxJurisdictionBreakdown>,
}

/// Receipt from committing a calculated tax transaction for filing/reporting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxCommitResult {
    pub provider: String,
    pub transaction_id: String,
    pub calculation_id: String,
    pub status: String,
}

/// Upstream tax calculation & reporting provider.
pub trait TaxProvider {
    /// Human name for logs and audit (`"stripe_tax"`, `"avalara"`, `"mock"`).
    fn name(&self) -> &'static str;

    /// Calculate tax for `request` without committing a filing record.
    fn calculate(&self, request: &TaxQuoteRequest) -> Result<TaxQuoteResult>;

    /// Commit a previously calculated tax quote for compliance reporting.
    fn commit(&self, calculation_id: &str, reference_id: &str) -> Result<TaxCommitResult> {
        let _ = (calculation_id, reference_id);
        Err(CommerceError::ExternalServiceError(format!(
            "tax provider '{}' does not support commit()",
            self.name()
        )))
    }
}

fn validate_quote_request(request: &TaxQuoteRequest) -> Result<Decimal> {
    if request.currency.trim().len() != 3 {
        return Err(CommerceError::ValidationError(
            "currency must be a 3-letter ISO 4217 code".into(),
        ));
    }
    if request.shipping_address.country.trim().is_empty() {
        return Err(CommerceError::ValidationError("shipping_address.country is required".into()));
    }
    if request.line_items.is_empty() {
        return Err(CommerceError::ValidationError(
            "at least one line item is required for tax calculation".into(),
        ));
    }
    if request.shipping_amount.is_sign_negative() {
        return Err(CommerceError::ValidationError("shipping_amount cannot be negative".into()));
    }

    let mut subtotal = request.shipping_amount;
    for line in &request.line_items {
        if line.quantity <= Decimal::ZERO {
            return Err(CommerceError::ValidationError(format!(
                "line '{}' quantity must be positive",
                line.id
            )));
        }
        if line.unit_price.is_sign_negative() {
            return Err(CommerceError::ValidationError(format!(
                "line '{}' unit_price cannot be negative",
                line.id
            )));
        }
        subtotal += line.quantity * line.unit_price;
    }
    Ok(subtotal.round_dp(2))
}

fn jurisdiction_label(addr: &TaxAddress) -> String {
    let country = addr.country.trim().to_uppercase();
    match addr.state.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(state) => format!("{country}-{}", state.to_uppercase()),
        None => country,
    }
}

fn rate_to_bps(total_tax: Decimal, subtotal: Decimal) -> u32 {
    if subtotal <= Decimal::ZERO || total_tax <= Decimal::ZERO {
        return 0;
    }
    let bps = ((total_tax / subtotal) * Decimal::from(10_000)).round_dp(0);
    bps.to_string().parse::<u32>().unwrap_or(0).min(10_000)
}

// ============================================================================
// MockTaxProvider (deterministic, offline)
// ============================================================================

/// Deterministic offline [`TaxProvider`] for unit tests, demos, and CI.
#[derive(Debug, Clone)]
pub struct MockTaxProvider {
    default_rate: Decimal,
}

impl Default for MockTaxProvider {
    fn default() -> Self {
        Self::new(Decimal::new(825, 4)) // 8.25%
    }
}

impl MockTaxProvider {
    /// Create a mock tax provider with a fixed fractional rate (e.g. `0.0825` = 8.25%).
    #[must_use]
    pub const fn new(default_rate: Decimal) -> Self {
        Self { default_rate }
    }

    fn rate_for(&self, addr: &TaxAddress, category: ProductTaxCategory) -> Decimal {
        if matches!(category, ProductTaxCategory::Exempt) {
            return Decimal::ZERO;
        }
        let country = addr.country.trim().to_uppercase();
        let state = addr.state.as_deref().unwrap_or("").trim().to_uppercase();
        match (country.as_str(), state.as_str()) {
            ("US", "OR" | "MT" | "NH" | "DE" | "AK") => Decimal::ZERO,
            ("US", "CA") => Decimal::new(825, 4),
            ("US", "NY") => Decimal::new(8875, 5),
            ("US", "TX") => Decimal::new(625, 4),
            ("DE", _) => Decimal::new(19, 2),
            ("GB" | "UK", _) => Decimal::new(20, 2),
            _ => self.default_rate,
        }
    }
}

impl TaxProvider for MockTaxProvider {
    fn name(&self) -> &'static str {
        "mock"
    }

    fn calculate(&self, request: &TaxQuoteRequest) -> Result<TaxQuoteResult> {
        let subtotal = validate_quote_request(request)?;
        let jurisdiction = jurisdiction_label(&request.shipping_address);

        let mut total_tax = Decimal::ZERO;
        for line in &request.line_items {
            let line_subtotal = (line.quantity * line.unit_price).round_dp(2);
            let rate = self.rate_for(&request.shipping_address, line.tax_category);
            total_tax += (line_subtotal * rate).round_dp(2);
        }
        if request.shipping_amount > Decimal::ZERO {
            let ship_rate = self.rate_for(&request.shipping_address, ProductTaxCategory::Standard);
            total_tax += (request.shipping_amount * ship_rate).round_dp(2);
        }
        total_tax = total_tax.round_dp(2);

        let effective_rate = if subtotal > Decimal::ZERO {
            (total_tax / subtotal).round_dp(6)
        } else {
            Decimal::ZERO
        };
        let effective_rate_bps = rate_to_bps(total_tax, subtotal);

        let breakdown = if total_tax > Decimal::ZERO {
            vec![TaxJurisdictionBreakdown {
                jurisdiction: jurisdiction.clone(),
                name: format!("{jurisdiction} Tax"),
                rate: effective_rate,
                amount: total_tax,
            }]
        } else {
            Vec::new()
        };

        Ok(TaxQuoteResult {
            provider: self.name().into(),
            calculation_id: format!("taxcalc_mock_{}", jurisdiction.to_lowercase()),
            currency: request.currency.to_uppercase(),
            jurisdiction,
            subtotal,
            total_tax,
            total: (subtotal + total_tax).round_dp(2),
            effective_rate_bps,
            breakdown,
        })
    }

    fn commit(&self, calculation_id: &str, reference_id: &str) -> Result<TaxCommitResult> {
        if calculation_id.trim().is_empty() || reference_id.trim().is_empty() {
            return Err(CommerceError::ValidationError(
                "calculation_id and reference_id are required".into(),
            ));
        }
        Ok(TaxCommitResult {
            provider: self.name().into(),
            transaction_id: format!("tax_mock_{reference_id}"),
            calculation_id: calculation_id.into(),
            status: "committed".into(),
        })
    }
}

// ============================================================================
// StripeTaxProvider (Stripe Tax Calculations & Transactions API)
// ============================================================================

#[cfg(feature = "events")]
#[derive(Debug, Deserialize)]
struct StripeTaxCalculationResponse {
    id: String,
    currency: String,
    amount_total: i64,
    tax_amount_exclusive: i64,
    #[serde(default)]
    tax_breakdown: Vec<StripeTaxBreakdownItem>,
}

#[cfg(feature = "events")]
#[derive(Debug, Deserialize)]
struct StripeTaxBreakdownItem {
    amount: i64,
    #[serde(default)]
    tax_rate_details: Option<StripeTaxRateDetails>,
}

#[cfg(feature = "events")]
#[derive(Debug, Deserialize)]
struct StripeTaxRateDetails {
    #[serde(default)]
    country: Option<String>,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    percentage_decimal: Option<String>,
    #[serde(default)]
    tax_type: Option<String>,
}

#[cfg(feature = "events")]
#[derive(Debug, Deserialize)]
struct StripeTaxTransactionResponse {
    id: String,
}

/// Stripe Tax provider (`POST /v1/tax/calculations` & `POST /v1/tax/transactions/create_from_calculation`).
#[cfg(feature = "events")]
#[derive(Clone)]
pub struct StripeTaxProvider {
    api_key: String,
    base_url: String,
    client: reqwest::blocking::Client,
}

#[cfg(feature = "events")]
impl std::fmt::Debug for StripeTaxProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StripeTaxProvider")
            .field("api_key", &"[REDACTED]")
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

#[cfg(feature = "events")]
fn currency_minor_decimals(currency: &str) -> u32 {
    match currency.trim().to_ascii_uppercase().as_str() {
        "BIF" | "CLP" | "DJF" | "GNF" | "JPY" | "KMF" | "KRW" | "MGA" | "PYG" | "RWF" | "UGX"
        | "VND" | "VUV" | "XAF" | "XOF" | "XPF" => 0,
        "BHD" | "JOD" | "KWD" | "OMR" | "TND" => 3,
        _ => 2,
    }
}

#[cfg(feature = "events")]
impl StripeTaxProvider {
    /// Production Stripe Tax endpoint with the caller-supplied secret key.
    pub fn new(api_key: impl Into<String>) -> Result<Self> {
        let key = api_key.into();
        if key.trim().is_empty() {
            return Err(CommerceError::ValidationError("stripe api_key is required".into()));
        }
        let client = crate::outbound_tls::blocking_client_builder()
            .timeout(std::time::Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| CommerceError::ExternalServiceError(format!("stripe_tax client: {e}")))?;
        Ok(Self { api_key: key, base_url: "https://api.stripe.com".into(), client })
    }

    /// Point at a mock/staging HTTP base URL.
    #[must_use]
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into().trim_end_matches('/').to_string();
        self
    }

    fn to_minor_units(amount: Decimal, currency: &str) -> Result<i64> {
        let decimals = currency_minor_decimals(currency);
        let factor = Decimal::from(10_i64.pow(decimals));
        let scaled = amount
            .checked_mul(factor)
            .ok_or_else(|| {
                CommerceError::ValidationError(format!(
                    "tax amount {amount} overflows minor units for {currency}"
                ))
            })?
            .round_dp(0);
        scaled.to_string().parse::<i64>().map_err(|_| {
            CommerceError::ValidationError(format!(
                "tax amount {amount} exceeds i64 minor-unit range for {currency}"
            ))
        })
    }

    fn from_minor_units(minor: i64, currency: &str) -> Decimal {
        Decimal::new(minor, currency_minor_decimals(currency))
    }
}

#[cfg(feature = "events")]
impl TaxProvider for StripeTaxProvider {
    fn name(&self) -> &'static str {
        "stripe_tax"
    }

    fn calculate(&self, request: &TaxQuoteRequest) -> Result<TaxQuoteResult> {
        let subtotal = validate_quote_request(request)?;
        let currency = request.currency.trim().to_lowercase();
        let decimals = currency_minor_decimals(&currency);

        let mut form: Vec<(String, String)> = vec![
            ("currency".into(), currency.clone()),
            (
                "customer_details[address][country]".into(),
                request.shipping_address.country.trim().to_uppercase(),
            ),
            ("customer_details[address_source]".into(), "shipping".into()),
        ];

        if let Some(customer_ref) =
            request.customer_reference.as_deref().map(str::trim).filter(|s| !s.is_empty())
        {
            form.push(("customer".into(), customer_ref.to_string()));
        }
        if let Some(state) = &request.shipping_address.state {
            form.push(("customer_details[address][state]".into(), state.clone()));
        }
        if let Some(city) = &request.shipping_address.city {
            form.push(("customer_details[address][city]".into(), city.clone()));
        }
        if let Some(postal) = &request.shipping_address.postal_code {
            form.push(("customer_details[address][postal_code]".into(), postal.clone()));
        }
        if let Some(line1) = &request.shipping_address.line1 {
            form.push(("customer_details[address][line1]".into(), line1.clone()));
        }
        if let Some(origin) = &request.origin_address {
            if !origin.country.trim().is_empty() {
                form.push((
                    "ship_from_details[address][country]".into(),
                    origin.country.trim().to_uppercase(),
                ));
            }
            if let Some(state) = &origin.state {
                form.push(("ship_from_details[address][state]".into(), state.clone()));
            }
            if let Some(city) = &origin.city {
                form.push(("ship_from_details[address][city]".into(), city.clone()));
            }
            if let Some(postal) = &origin.postal_code {
                form.push(("ship_from_details[address][postal_code]".into(), postal.clone()));
            }
            if let Some(line1) = &origin.line1 {
                form.push(("ship_from_details[address][line1]".into(), line1.clone()));
            }
        }
        if request.shipping_amount > Decimal::ZERO {
            form.push((
                "shipping_cost[amount]".into(),
                Self::to_minor_units(request.shipping_amount, &currency)?.to_string(),
            ));
        }

        for (idx, line) in request.line_items.iter().enumerate() {
            let line_total = (line.quantity * line.unit_price).round_dp(decimals);
            form.push((
                format!("line_items[{idx}][amount]"),
                Self::to_minor_units(line_total, &currency)?.to_string(),
            ));
            form.push((format!("line_items[{idx}][reference]"), line.id.clone()));
            let effective_tax_code = line.tax_code.as_deref().or(match line.tax_category {
                ProductTaxCategory::Exempt => Some("txcd_00000000"),
                _ => None,
            });
            if let Some(code) = effective_tax_code {
                form.push((format!("line_items[{idx}][tax_code]"), code.to_string()));
            }
        }

        let url = format!("{}/v1/tax/calculations", self.base_url);
        let resp =
            self.client.post(&url).bearer_auth(&self.api_key).form(&form).send().map_err(|e| {
                CommerceError::ExternalServiceError(format!("stripe_tax request: {e}"))
            })?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().unwrap_or_default();
            return Err(CommerceError::ExternalServiceError(format!(
                "stripe_tax HTTP {status}: {body}"
            )));
        }

        let parsed: StripeTaxCalculationResponse = resp.json().map_err(|e| {
            CommerceError::ExternalServiceError(format!("stripe_tax parse error: {e}"))
        })?;

        let resp_currency = if parsed.currency.trim().is_empty() {
            currency.as_str()
        } else {
            parsed.currency.as_str()
        };
        let total_tax = Self::from_minor_units(parsed.tax_amount_exclusive, resp_currency);
        let total = Self::from_minor_units(parsed.amount_total, resp_currency);
        let jurisdiction = jurisdiction_label(&request.shipping_address);
        let breakdown = parsed
            .tax_breakdown
            .into_iter()
            .map(|item| {
                let details = item.tax_rate_details;
                let j = details
                    .as_ref()
                    .and_then(|d| match (&d.country, &d.state) {
                        (Some(c), Some(s)) if !s.is_empty() => Some(format!("{c}-{s}")),
                        (Some(c), _) => Some(c.clone()),
                        _ => None,
                    })
                    .unwrap_or_else(|| jurisdiction.clone());
                let pct = details
                    .as_ref()
                    .and_then(|d| d.percentage_decimal.as_deref())
                    .and_then(|s| s.parse::<Decimal>().ok())
                    .map(|p| (p / Decimal::from(100)).round_dp(6))
                    .unwrap_or(Decimal::ZERO);
                let name = details.and_then(|d| d.tax_type).unwrap_or_else(|| format!("{j} Tax"));
                TaxJurisdictionBreakdown {
                    jurisdiction: j,
                    name,
                    rate: pct,
                    amount: Self::from_minor_units(item.amount, resp_currency),
                }
            })
            .collect();

        Ok(TaxQuoteResult {
            provider: self.name().into(),
            calculation_id: parsed.id,
            currency: parsed.currency.to_uppercase(),
            jurisdiction,
            subtotal,
            total_tax,
            total,
            effective_rate_bps: rate_to_bps(total_tax, subtotal),
            breakdown,
        })
    }

    fn commit(&self, calculation_id: &str, reference_id: &str) -> Result<TaxCommitResult> {
        if calculation_id.trim().is_empty() || reference_id.trim().is_empty() {
            return Err(CommerceError::ValidationError(
                "calculation_id and reference_id are required".into(),
            ));
        }
        let url = format!("{}/v1/tax/transactions/create_from_calculation", self.base_url);
        let form = [("calculation", calculation_id), ("reference", reference_id)];
        let resp =
            self.client.post(&url).bearer_auth(&self.api_key).form(&form).send().map_err(|e| {
                CommerceError::ExternalServiceError(format!("stripe_tax commit: {e}"))
            })?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().unwrap_or_default();
            return Err(CommerceError::ExternalServiceError(format!(
                "stripe_tax commit HTTP {status}: {body}"
            )));
        }

        let parsed: StripeTaxTransactionResponse = resp.json().map_err(|e| {
            CommerceError::ExternalServiceError(format!("stripe_tax commit parse: {e}"))
        })?;

        Ok(TaxCommitResult {
            provider: self.name().into(),
            transaction_id: parsed.id,
            calculation_id: calculation_id.into(),
            status: "committed".into(),
        })
    }
}

// ============================================================================
// AvalaraProvider (Avalara `AvaTax` REST v2)
// ============================================================================

#[cfg(feature = "events")]
#[derive(Debug, Deserialize)]
struct AvalaraTransactionResponse {
    #[serde(default)]
    code: String,
    #[serde(rename = "totalTax", default)]
    total_tax: Decimal,
    #[serde(default)]
    summary: Vec<AvalaraSummaryItem>,
}

#[cfg(feature = "events")]
#[derive(Debug, Deserialize)]
struct AvalaraSummaryItem {
    #[serde(rename = "jurisName", default)]
    juris_name: String,
    #[serde(rename = "taxName", default)]
    tax_name: String,
    #[serde(default)]
    rate: Decimal,
    #[serde(default)]
    tax: Decimal,
}

/// Avalara `AvaTax` REST v2 provider (Basic auth with account ID + license key).
#[cfg(feature = "events")]
#[derive(Clone)]
pub struct AvalaraProvider {
    account_id: String,
    license_key: String,
    company_code: String,
    base_url: String,
    client: reqwest::blocking::Client,
}

#[cfg(feature = "events")]
impl std::fmt::Debug for AvalaraProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AvalaraProvider")
            .field("account_id", &self.account_id)
            .field("license_key", &"[REDACTED]")
            .field("company_code", &self.company_code)
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

#[cfg(feature = "events")]
impl AvalaraProvider {
    /// Create a production `AvaTax` provider. Use [`Self::sandbox`] for sandbox testing.
    pub fn new(
        account_id: impl Into<String>,
        license_key: impl Into<String>,
        company_code: impl Into<String>,
    ) -> Result<Self> {
        let account_id = account_id.into();
        let license_key = license_key.into();
        let company_code = company_code.into();
        if account_id.trim().is_empty()
            || license_key.trim().is_empty()
            || company_code.trim().is_empty()
        {
            return Err(CommerceError::ValidationError(
                "avalara account_id, license_key, and company_code are required".into(),
            ));
        }
        let client = crate::outbound_tls::blocking_client_builder()
            .timeout(std::time::Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| CommerceError::ExternalServiceError(format!("avalara client: {e}")))?;
        Ok(Self {
            account_id,
            license_key,
            company_code,
            base_url: "https://rest.avatax.com".into(),
            client,
        })
    }

    /// Create an `AvaTax` sandbox provider.
    pub fn sandbox(
        account_id: impl Into<String>,
        license_key: impl Into<String>,
        company_code: impl Into<String>,
    ) -> Result<Self> {
        Ok(Self::new(account_id, license_key, company_code)?
            .with_base_url("https://sandbox-rest.avatax.com"))
    }

    /// Override base URL (for mock servers/tests).
    #[must_use]
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into().trim_end_matches('/').to_string();
        self
    }
}

#[cfg(feature = "events")]
impl TaxProvider for AvalaraProvider {
    fn name(&self) -> &'static str {
        "avalara"
    }

    fn calculate(&self, request: &TaxQuoteRequest) -> Result<TaxQuoteResult> {
        let subtotal = validate_quote_request(request)?;
        let decimals = currency_minor_decimals(&request.currency);
        let mut lines: Vec<serde_json::Value> = request
            .line_items
            .iter()
            .map(|line| {
                let mut obj = serde_json::json!({
                    "number": line.id,
                    "quantity": line.quantity,
                    "amount": (line.quantity * line.unit_price).round_dp(decimals),
                });
                let effective_tax_code = line.tax_code.as_deref().or(match line.tax_category {
                    ProductTaxCategory::Exempt => Some("NT"),
                    _ => None,
                });
                if let Some(code) = effective_tax_code {
                    obj["taxCode"] = serde_json::Value::String(code.to_string());
                }
                obj
            })
            .collect();

        if request.shipping_amount > Decimal::ZERO {
            lines.push(serde_json::json!({
                "number": "shipping",
                "quantity": 1,
                "amount": request.shipping_amount.round_dp(decimals),
                "taxCode": "FR020100",
            }));
        }

        let ship_to = serde_json::json!({
            "line1": request.shipping_address.line1.as_deref().unwrap_or(""),
            "city": request.shipping_address.city.as_deref().unwrap_or(""),
            "region": request.shipping_address.state.as_deref().unwrap_or(""),
            "country": request.shipping_address.country.to_uppercase(),
            "postalCode": request.shipping_address.postal_code.as_deref().unwrap_or(""),
        });
        let addresses = if let Some(origin) = &request.origin_address {
            serde_json::json!({
                "shipFrom": {
                    "line1": origin.line1.as_deref().unwrap_or(""),
                    "city": origin.city.as_deref().unwrap_or(""),
                    "region": origin.state.as_deref().unwrap_or(""),
                    "country": origin.country.to_uppercase(),
                    "postalCode": origin.postal_code.as_deref().unwrap_or(""),
                },
                "shipTo": ship_to,
            })
        } else {
            serde_json::json!({
                "singleLocation": ship_to,
            })
        };

        let mut payload = serde_json::json!({
            "type": "SalesOrder",
            "companyCode": self.company_code,
            "date": chrono::Utc::now().format("%Y-%m-%d").to_string(),
            "customerCode": request.customer_reference.as_deref().unwrap_or("GUEST"),
            "currencyCode": request.currency.to_uppercase(),
            "commit": false,
            "addresses": addresses,
            "lines": lines,
        });
        if let Some(code) = request.reference_id.as_deref().map(str::trim).filter(|s| !s.is_empty())
        {
            payload["code"] = serde_json::Value::String(code.to_string());
        }

        let url = format!("{}/api/v2/transactions/create", self.base_url);
        let resp = self
            .client
            .post(&url)
            .basic_auth(&self.account_id, Some(&self.license_key))
            .json(&payload)
            .send()
            .map_err(|e| CommerceError::ExternalServiceError(format!("avalara request: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().unwrap_or_default();
            return Err(CommerceError::ExternalServiceError(format!(
                "avalara HTTP {status}: {body}"
            )));
        }

        let parsed: AvalaraTransactionResponse = resp.json().map_err(|e| {
            CommerceError::ExternalServiceError(format!("avalara parse error: {e}"))
        })?;

        let jurisdiction = jurisdiction_label(&request.shipping_address);
        let total_tax = parsed.total_tax.round_dp(2);
        let breakdown = parsed
            .summary
            .into_iter()
            .map(|s| TaxJurisdictionBreakdown {
                jurisdiction: if s.juris_name.is_empty() {
                    jurisdiction.clone()
                } else {
                    s.juris_name
                },
                name: s.tax_name,
                rate: s.rate,
                amount: s.tax.round_dp(2),
            })
            .collect();

        Ok(TaxQuoteResult {
            provider: self.name().into(),
            calculation_id: parsed.code,
            currency: request.currency.to_uppercase(),
            jurisdiction,
            subtotal,
            total_tax,
            total: (subtotal + total_tax).round_dp(2),
            effective_rate_bps: rate_to_bps(total_tax, subtotal),
            breakdown,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn sample_request(country: &str, state: Option<&str>) -> TaxQuoteRequest {
        TaxQuoteRequest {
            currency: "USD".into(),
            shipping_address: TaxAddress {
                country: country.into(),
                state: state.map(Into::into),
                city: Some("San Francisco".into()),
                postal_code: Some("94107".into()),
                line1: Some("100 Main St".into()),
                ..Default::default()
            },
            origin_address: None,
            line_items: vec![TaxQuoteLine {
                id: "line-1".into(),
                quantity: dec!(2),
                unit_price: dec!(50.00),
                tax_category: ProductTaxCategory::Standard,
                tax_code: None,
            }],
            shipping_amount: dec!(0.00),
            customer_reference: Some("cust-1".into()),
            reference_id: None,
        }
    }

    #[test]
    fn mock_provider_calculates_exact_decimal_ca_tax() {
        let provider = MockTaxProvider::default();
        let quote = provider.calculate(&sample_request("US", Some("CA"))).expect("quote");
        assert_eq!(quote.jurisdiction, "US-CA");
        assert_eq!(quote.subtotal, dec!(100.00));
        assert_eq!(quote.total_tax, dec!(8.25));
        assert_eq!(quote.total, dec!(108.25));
        assert_eq!(quote.effective_rate_bps, 825);
        assert_eq!(quote.breakdown.len(), 1);
    }

    #[test]
    fn mock_provider_respects_tax_free_states_and_exempt_items() {
        let provider = MockTaxProvider::default();
        let oregon = provider.calculate(&sample_request("US", Some("OR"))).expect("quote");
        assert_eq!(oregon.total_tax, dec!(0.00));
        assert_eq!(oregon.effective_rate_bps, 0);

        let mut exempt = sample_request("US", Some("CA"));
        exempt.line_items[0].tax_category = ProductTaxCategory::Exempt;
        let res = provider.calculate(&exempt).expect("exempt quote");
        assert_eq!(res.total_tax, dec!(0.00));
    }

    #[test]
    fn mock_provider_commit_succeeds_and_rejects_empty_ids() {
        let provider = MockTaxProvider::default();
        let commit = provider.commit("taxcalc_mock_us-ca", "ord-123").expect("commit");
        assert_eq!(commit.status, "committed");
        assert_eq!(commit.transaction_id, "tax_mock_ord-123");
        assert!(provider.commit("", "ord-123").is_err());
    }

    #[test]
    fn validation_rejects_invalid_requests() {
        let provider = MockTaxProvider::default();
        let mut req = sample_request("US", Some("CA"));
        req.line_items.clear();
        assert!(provider.calculate(&req).is_err());

        let mut neg = sample_request("US", Some("CA"));
        neg.shipping_amount = dec!(-1.00);
        assert!(provider.calculate(&neg).is_err());
    }
}
