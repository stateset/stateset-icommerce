//! Tax calculation operations
//!
//! Provides multi-jurisdiction tax calculation with support for:
//! - US sales tax (state, county, city)
//! - EU VAT (standard, reduced, zero-rated)
//! - Canadian GST/HST/PST/QST
//! - Customer exemptions (resale, non-profit, etc.)

use chrono::NaiveDate;
use rust_decimal::Decimal;
use stateset_core::{
    CreateTaxExemption, CreateTaxJurisdiction, CreateTaxRate, ProductTaxCategory, Result,
    TaxAddress, TaxCalculationRequest, TaxCalculationResult, TaxExemption, TaxJurisdiction,
    TaxJurisdictionFilter, TaxLineItem, TaxRate, TaxRateFilter, TaxSettings,
};
use stateset_db::Database;
use std::sync::Arc;
use uuid::Uuid;

/// Tax calculation and management interface.
///
/// Provides tax rate management, exemption handling, and tax calculation
/// for commerce operations.
///
/// # Example
///
/// ```rust,no_run
/// use stateset_embedded::{Commerce, TaxAddress, TaxCalculationRequest, TaxLineItem, ProductTaxCategory};
/// use rust_decimal_macros::dec;
///
/// let commerce = Commerce::new("./store.db")?;
///
/// // Calculate tax for a transaction
/// let result = commerce.tax().calculate(TaxCalculationRequest {
///     line_items: vec![TaxLineItem {
///         id: "item-1".into(),
///         quantity: dec!(2),
///         unit_price: dec!(29.99),
///         tax_category: ProductTaxCategory::Standard,
///         ..Default::default()
///     }],
///     shipping_address: TaxAddress {
///         country: "US".into(),
///         state: Some("CA".into()),
///         postal_code: Some("90210".into()),
///         ..Default::default()
///     },
///     ..Default::default()
/// })?;
///
/// println!("Subtotal: ${}", result.subtotal);
/// println!("Tax: ${}", result.total_tax);
/// println!("Total: ${}", result.total);
/// # Ok::<(), stateset_embedded::CommerceError>(())
/// ```
pub struct Tax {
    db: Arc<dyn Database>,
}

impl std::fmt::Debug for Tax {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tax").finish_non_exhaustive()
    }
}

impl Tax {
    pub(crate) fn new(db: Arc<dyn Database>) -> Self {
        Self { db }
    }

    // ========================================================================
    // Tax Calculation
    // ========================================================================

    /// Calculate tax for a transaction.
    ///
    /// Given line items and shipping address, calculates applicable taxes
    /// based on jurisdiction rules, product categories, and customer exemptions.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use stateset_embedded::*;
    /// use rust_decimal_macros::dec;
    ///
    /// # let commerce = Commerce::new(":memory:")?;
    /// let result = commerce.tax().calculate(TaxCalculationRequest {
    ///     line_items: vec![TaxLineItem {
    ///         id: "item-1".into(),
    ///         quantity: dec!(2),
    ///         unit_price: dec!(29.99),
    ///         tax_category: ProductTaxCategory::Standard,
    ///         ..Default::default()
    ///     }],
    ///     shipping_address: TaxAddress {
    ///         country: "US".into(),
    ///         state: Some("CA".into()),
    ///         ..Default::default()
    ///     },
    ///     ..Default::default()
    /// })?;
    ///
    /// println!("Tax breakdown:");
    /// for breakdown in &result.tax_breakdown {
    ///     println!("  {}: {}% = ${}", breakdown.rate_name, breakdown.rate * dec!(100), breakdown.tax_amount);
    /// }
    /// # Ok::<(), CommerceError>(())
    /// ```
    pub fn calculate(&self, request: TaxCalculationRequest) -> Result<TaxCalculationResult> {
        self.db.tax().calculate_tax(request)
    }

    /// Calculate tax using an upstream [`crate::TaxProvider`] (such as Stripe Tax,
    /// Avalara `AvaTax`, or [`crate::MockTaxProvider`]).
    pub fn calculate_with_provider(
        &self,
        provider: &dyn crate::TaxProvider,
        request: &crate::TaxQuoteRequest,
    ) -> Result<crate::TaxQuoteResult> {
        provider.calculate(request)
    }

    /// Commit a previously calculated upstream tax quote for filing/reporting.
    pub fn commit_with_provider(
        &self,
        provider: &dyn crate::TaxProvider,
        calculation_id: &str,
        reference_id: &str,
    ) -> Result<crate::TaxCommitResult> {
        provider.commit(calculation_id, reference_id)
    }

    /// Calculate tax for a single item (convenience method).
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use stateset_embedded::*;
    /// use rust_decimal_macros::dec;
    ///
    /// # let commerce = Commerce::new(":memory:")?;
    /// let tax = commerce.tax().calculate_for_item(
    ///     dec!(99.99),                    // unit price
    ///     dec!(2),                        // quantity
    ///     ProductTaxCategory::Standard,    // category
    ///     &TaxAddress {
    ///         country: "US".into(),
    ///         state: Some("TX".into()),
    ///         ..Default::default()
    ///     },
    /// )?;
    ///
    /// println!("Tax: ${}", tax);
    /// # Ok::<(), CommerceError>(())
    /// ```
    pub fn calculate_for_item(
        &self,
        unit_price: Decimal,
        quantity: Decimal,
        category: ProductTaxCategory,
        shipping_address: &TaxAddress,
    ) -> Result<Decimal> {
        let request = TaxCalculationRequest {
            line_items: vec![TaxLineItem {
                id: "single".into(),
                quantity,
                unit_price,
                tax_category: category,
                ..Default::default()
            }],
            shipping_address: shipping_address.clone(),
            ..Default::default()
        };

        let result = self.calculate(request)?;
        Ok(result.total_tax)
    }

    /// Get the effective tax rate for an address and category.
    ///
    /// Returns the combined tax rate that would apply to a standard purchase.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use stateset_embedded::*;
    /// # let commerce = Commerce::new(":memory:")?;
    /// let rate = commerce.tax().get_effective_rate(
    ///     &TaxAddress {
    ///         country: "US".into(),
    ///         state: Some("CA".into()),
    ///         city: Some("Los Angeles".into()),
    ///         ..Default::default()
    ///     },
    ///     ProductTaxCategory::Standard,
    /// )?;
    ///
    /// println!("Effective tax rate: {}%", rate * rust_decimal_macros::dec!(100));
    /// # Ok::<(), CommerceError>(())
    /// ```
    /// Returns zero when tax is disabled for the store
    /// ([`TaxSettings::enabled`]), so this agrees with what
    /// [`Self::calculate`] would actually charge.
    pub fn get_effective_rate(
        &self,
        address: &TaxAddress,
        category: ProductTaxCategory,
    ) -> Result<Decimal> {
        if !self.is_enabled()? {
            return Ok(Decimal::ZERO);
        }
        let today = chrono::Utc::now().date_naive();
        let rates = self.db.tax().get_rates_for_address(address, category, today)?;

        let total_rate: Decimal = rates.iter().filter(|r| !r.is_compound).map(|r| r.rate).sum();

        Ok(total_rate)
    }

    // ========================================================================
    // Jurisdiction Operations
    // ========================================================================

    /// Get a tax jurisdiction by ID.
    pub fn get_jurisdiction(&self, id: Uuid) -> Result<Option<TaxJurisdiction>> {
        self.db.tax().get_jurisdiction(id)
    }

    /// Get a tax jurisdiction by code (e.g., "US-CA").
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use stateset_embedded::*;
    /// # let commerce = Commerce::new(":memory:")?;
    /// if let Some(jurisdiction) = commerce.tax().get_jurisdiction_by_code("US-CA")? {
    ///     println!("{}: {}", jurisdiction.code, jurisdiction.name);
    /// }
    /// # Ok::<(), CommerceError>(())
    /// ```
    pub fn get_jurisdiction_by_code(&self, code: &str) -> Result<Option<TaxJurisdiction>> {
        self.db.tax().get_jurisdiction_by_code(code)
    }

    /// List tax jurisdictions with optional filtering.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use stateset_embedded::*;
    /// # let commerce = Commerce::new(":memory:")?;
    /// // List all US state jurisdictions
    /// let states = commerce.tax().list_jurisdictions(TaxJurisdictionFilter {
    ///     country_code: Some("US".into()),
    ///     level: Some(JurisdictionLevel::State),
    ///     active_only: true,
    ///     ..Default::default()
    /// })?;
    ///
    /// for state in states {
    ///     println!("{}: {}", state.code, state.name);
    /// }
    /// # Ok::<(), CommerceError>(())
    /// ```
    pub fn list_jurisdictions(
        &self,
        filter: TaxJurisdictionFilter,
    ) -> Result<Vec<TaxJurisdiction>> {
        self.db.tax().list_jurisdictions(filter)
    }

    /// Create a new tax jurisdiction.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use stateset_embedded::*;
    /// # let commerce = Commerce::new(":memory:")?;
    /// let jurisdiction = commerce.tax().create_jurisdiction(CreateTaxJurisdiction {
    ///     name: "Los Angeles".into(),
    ///     code: "US-CA-LA".into(),
    ///     level: JurisdictionLevel::City,
    ///     country_code: "US".into(),
    ///     state_code: Some("CA".into()),
    ///     city: Some("Los Angeles".into()),
    ///     ..Default::default()
    /// })?;
    /// # Ok::<(), CommerceError>(())
    /// ```
    pub fn create_jurisdiction(&self, input: CreateTaxJurisdiction) -> Result<TaxJurisdiction> {
        self.db.tax().create_jurisdiction(input)
    }

    // ========================================================================
    // Tax Rate Operations
    // ========================================================================

    /// Get a tax rate by ID.
    pub fn get_rate(&self, id: Uuid) -> Result<Option<TaxRate>> {
        self.db.tax().get_rate(id)
    }

    /// List tax rates with optional filtering.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use stateset_embedded::*;
    /// # let commerce = Commerce::new(":memory:")?;
    /// # let jurisdiction_id = uuid::Uuid::new_v4();
    /// // Get all active rates for a jurisdiction
    /// let rates = commerce.tax().list_rates(TaxRateFilter {
    ///     jurisdiction_id: Some(jurisdiction_id),
    ///     active_only: true,
    ///     ..Default::default()
    /// })?;
    ///
    /// for rate in rates {
    ///     println!("{}: {}%", rate.name, rate.rate * rust_decimal_macros::dec!(100));
    /// }
    /// # Ok::<(), CommerceError>(())
    /// ```
    pub fn list_rates(&self, filter: TaxRateFilter) -> Result<Vec<TaxRate>> {
        self.db.tax().list_rates(filter)
    }

    /// Create a new tax rate.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use stateset_embedded::*;
    /// use rust_decimal_macros::dec;
    ///
    /// # let commerce = Commerce::new(":memory:")?;
    /// # let jurisdiction_id = uuid::Uuid::new_v4();
    /// let rate = commerce.tax().create_rate(CreateTaxRate {
    ///     jurisdiction_id,
    ///     tax_type: TaxType::SalesTax,
    ///     product_category: ProductTaxCategory::Standard,
    ///     rate: dec!(0.0825),  // 8.25%
    ///     name: "City Sales Tax".into(),
    ///     effective_from: chrono::Utc::now().date_naive(),
    ///     ..Default::default()
    /// })?;
    /// # Ok::<(), CommerceError>(())
    /// ```
    pub fn create_rate(&self, input: CreateTaxRate) -> Result<TaxRate> {
        self.db.tax().create_rate(input)
    }

    /// Get rates for a specific address and product category.
    ///
    /// Returns all applicable tax rates sorted by priority.
    pub fn get_rates_for_address(
        &self,
        address: &TaxAddress,
        category: ProductTaxCategory,
        date: NaiveDate,
    ) -> Result<Vec<TaxRate>> {
        self.db.tax().get_rates_for_address(address, category, date)
    }

    // ========================================================================
    // Exemption Operations
    // ========================================================================

    /// Get an exemption by ID.
    pub fn get_exemption(&self, id: Uuid) -> Result<Option<TaxExemption>> {
        self.db.tax().get_exemption(id)
    }

    /// Get active exemptions for a customer.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use stateset_embedded::*;
    /// # let commerce = Commerce::new(":memory:")?;
    /// # let customer_id = uuid::Uuid::new_v4();
    /// let exemptions = commerce.tax().get_customer_exemptions(customer_id)?;
    ///
    /// for exemption in exemptions {
    ///     println!("Type: {:?}", exemption.exemption_type);
    ///     if let Some(cert) = &exemption.certificate_number {
    ///         println!("Certificate: {}", cert);
    ///     }
    /// }
    /// # Ok::<(), CommerceError>(())
    /// ```
    pub fn get_customer_exemptions(&self, customer_id: Uuid) -> Result<Vec<TaxExemption>> {
        self.db.tax().get_customer_exemptions(customer_id)
    }

    /// Create a tax exemption for a customer.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use stateset_embedded::*;
    /// # let commerce = Commerce::new(":memory:")?;
    /// # let customer_id = uuid::Uuid::new_v4();
    /// let exemption = commerce.tax().create_exemption(CreateTaxExemption {
    ///     customer_id,
    ///     exemption_type: ExemptionType::Resale,
    ///     certificate_number: Some("RS-12345".into()),
    ///     issuing_authority: Some("California".into()),
    ///     jurisdiction_ids: vec![], // empty = every jurisdiction
    ///     exempt_categories: vec![], // empty = every product category
    ///     effective_from: chrono::Utc::now().date_naive(),
    ///     expires_at: Some(chrono::Utc::now().date_naive() + chrono::Duration::days(365)),
    ///     notes: None,
    /// })?;
    /// # Ok::<(), CommerceError>(())
    /// ```
    pub fn create_exemption(&self, input: CreateTaxExemption) -> Result<TaxExemption> {
        self.db.tax().create_exemption(input)
    }

    /// Mark an exemption certificate as verified, or revoke that verification.
    ///
    /// Exemptions are created **unverified** and tax calculation honours only
    /// verified ones, so this is the step that makes a certificate take
    /// effect. Without it an exemption could be created through the public
    /// API and never honoured.
    ///
    /// # Errors
    ///
    /// Returns [`CommerceError::NotFound`](stateset_core::CommerceError::NotFound)
    /// if no exemption has `id`.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use stateset_embedded::*;
    /// # let commerce = Commerce::new(":memory:")?;
    /// # let input = CreateTaxExemption {
    /// #     customer_id: uuid::Uuid::new_v4(),
    /// #     exemption_type: ExemptionType::Resale,
    /// #     certificate_number: Some("RS-12345".into()),
    /// #     issuing_authority: None,
    /// #     jurisdiction_ids: vec![],
    /// #     exempt_categories: vec![],
    /// #     effective_from: chrono::Utc::now().date_naive(),
    /// #     expires_at: None,
    /// #     notes: None,
    /// # };
    /// let exemption = commerce.tax().create_exemption(input)?;
    /// assert!(!exemption.verified);
    /// let verified = commerce.tax().verify_exemption(exemption.id, true)?;
    /// assert!(verified.verified);
    /// # Ok::<(), CommerceError>(())
    /// ```
    pub fn verify_exemption(&self, id: Uuid, verified: bool) -> Result<TaxExemption> {
        self.db.tax().verify_exemption(id, verified)
    }

    /// Check whether a customer has an exemption that tax calculation would
    /// actually honour **today** — active, verified, and inside its validity
    /// window (see [`TaxExemption::is_effective_on`]).
    ///
    /// This deliberately agrees with the engine. Reporting "exempt" for any
    /// stored row, verified or not, contradicted the tax that was then
    /// charged.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use stateset_embedded::*;
    /// # let commerce = Commerce::new(":memory:")?;
    /// # let customer_id = uuid::Uuid::new_v4();
    /// if commerce.tax().customer_is_exempt(customer_id)? {
    ///     println!("Customer has a tax exemption in force");
    /// }
    /// # Ok::<(), CommerceError>(())
    /// ```
    pub fn customer_is_exempt(&self, customer_id: Uuid) -> Result<bool> {
        self.customer_is_exempt_on(customer_id, chrono::Utc::now().date_naive())
    }

    /// Whether a customer has an exemption in force on `date` — the same test
    /// [`Self::calculate`] applies to the request's transaction date.
    pub fn customer_is_exempt_on(&self, customer_id: Uuid, date: NaiveDate) -> Result<bool> {
        let exemptions = self.get_customer_exemptions(customer_id)?;
        Ok(exemptions.iter().any(|e| e.is_effective_on(date)))
    }

    // ========================================================================
    // Settings Operations
    // ========================================================================

    /// Get tax settings.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use stateset_embedded::*;
    /// # let commerce = Commerce::new(":memory:")?;
    /// let settings = commerce.tax().get_settings()?;
    ///
    /// println!("Tax enabled: {}", settings.enabled);
    /// println!("Tax shipping: {}", settings.tax_shipping);
    /// println!("Calculation method: {:?}", settings.calculation_method);
    /// # Ok::<(), CommerceError>(())
    /// ```
    pub fn get_settings(&self) -> Result<TaxSettings> {
        self.db.tax().get_settings()
    }

    /// Update tax settings.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use stateset_embedded::*;
    /// # let commerce = Commerce::new(":memory:")?;
    /// let mut settings = commerce.tax().get_settings()?;
    /// settings.tax_shipping = true;
    /// settings.decimal_places = 2;
    ///
    /// commerce.tax().update_settings(settings)?;
    /// # Ok::<(), CommerceError>(())
    /// ```
    pub fn update_settings(&self, settings: TaxSettings) -> Result<TaxSettings> {
        self.db.tax().update_settings(settings)
    }

    /// Enable or disable tax calculation.
    pub fn set_enabled(&self, enabled: bool) -> Result<TaxSettings> {
        let mut settings = self.get_settings()?;
        settings.enabled = enabled;
        self.update_settings(settings)
    }

    /// Check if tax calculation is enabled.
    pub fn is_enabled(&self) -> Result<bool> {
        let settings = self.get_settings()?;
        Ok(settings.enabled)
    }

    // ========================================================================
    // Helper Methods
    // ========================================================================

    /// Get US state tax information.
    ///
    /// Returns pre-configured tax information for a US state.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use stateset_embedded::*;
    /// if let Some(info) = stateset_core::get_us_state_tax_info("CA") {
    ///     println!("California state rate: {}%", info.state_rate * rust_decimal_macros::dec!(100));
    ///     println!("Has local taxes: {}", info.has_local_taxes);
    ///     println!("Tax shipping: {}", info.tax_shipping);
    /// }
    /// ```
    #[must_use]
    pub fn get_us_state_info(state_code: &str) -> Option<stateset_core::UsStateTaxInfo> {
        stateset_core::get_us_state_tax_info(state_code)
    }

    /// Get EU VAT information.
    ///
    /// Returns pre-configured VAT rates for an EU country.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use stateset_embedded::*;
    /// if let Some(info) = stateset_core::get_eu_vat_info("DE") {
    ///     println!("Germany standard VAT: {}%", info.standard_rate * rust_decimal_macros::dec!(100));
    ///     if let Some(reduced) = info.reduced_rate {
    ///         println!("Reduced rate: {}%", reduced * rust_decimal_macros::dec!(100));
    ///     }
    /// }
    /// ```
    #[must_use]
    pub fn get_eu_vat_info(country_code: &str) -> Option<stateset_core::EuVatInfo> {
        stateset_core::get_eu_vat_info(country_code)
    }

    /// Get Canadian tax information.
    ///
    /// Returns pre-configured tax rates for a Canadian province.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// # use stateset_embedded::*;
    /// if let Some(info) = stateset_core::get_canadian_tax_info("ON") {
    ///     println!("Ontario total rate: {}%", info.total_rate * rust_decimal_macros::dec!(100));
    ///     if let Some(hst) = info.hst_rate {
    ///         println!("HST: {}%", hst * rust_decimal_macros::dec!(100));
    ///     }
    /// }
    /// ```
    #[must_use]
    pub fn get_canadian_tax_info(province_code: &str) -> Option<stateset_core::CanadianTaxInfo> {
        stateset_core::get_canadian_tax_info(province_code)
    }

    /// Check if a country is in the EU.
    #[must_use]
    pub fn is_eu_country(country_code: &str) -> bool {
        stateset_core::is_eu_member(country_code)
    }
}
