#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Currency Types + API
// ============================================================================

fn parse_currency(code: &str) -> PyResult<stateset_core::Currency> {
    use std::str::FromStr;
    stateset_core::Currency::from_str(code)
        .map_err(|e| PyValueError::new_err(format!("Invalid currency code '{}': {}", code, e)))
}

fn parse_rounding_mode(mode: &str) -> PyResult<stateset_core::RoundingMode> {
    match mode.to_lowercase().as_str() {
        "half_up" => Ok(stateset_core::RoundingMode::HalfUp),
        "half_down" => Ok(stateset_core::RoundingMode::HalfDown),
        "up" => Ok(stateset_core::RoundingMode::Up),
        "down" => Ok(stateset_core::RoundingMode::Down),
        "half_even" => Ok(stateset_core::RoundingMode::HalfEven),
        other => Err(unknown_variant(
            "rounding_mode",
            other,
            &["half_up", "half_down", "up", "down", "half_even"],
        )),
    }
}

fn rounding_mode_to_string(mode: &stateset_core::RoundingMode) -> String {
    match mode {
        stateset_core::RoundingMode::HalfUp => "half_up".to_string(),
        stateset_core::RoundingMode::HalfDown => "half_down".to_string(),
        stateset_core::RoundingMode::Up => "up".to_string(),
        stateset_core::RoundingMode::Down => "down".to_string(),
        stateset_core::RoundingMode::HalfEven => "half_even".to_string(),
        _ => "half_up".to_string(),
    }
}

/// Exchange rate between currencies.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ExchangeRate {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) base_currency: String,
    #[pyo3(get)]
    pub(crate) quote_currency: String,
    #[pyo3(get)]
    pub(crate) rate: f64,
    #[pyo3(get)]
    pub(crate) rate_exact: String,
    #[pyo3(get)]
    pub(crate) source: String,
    #[pyo3(get)]
    pub(crate) rate_at: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::ExchangeRate> for ExchangeRate {
    fn from(r: stateset_core::ExchangeRate) -> Self {
        let rate_exact = r.rate.to_string();
        Self {
            id: r.id.to_string(),
            base_currency: r.base_currency.code().to_string(),
            quote_currency: r.quote_currency.code().to_string(),
            rate: dec_to_f64(&r.rate),
            rate_exact,
            source: r.source,
            rate_at: r.rate_at.to_rfc3339(),
            created_at: r.created_at.to_rfc3339(),
            updated_at: r.updated_at.to_rfc3339(),
        }
    }
}

/// Result of a currency conversion.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ConversionResult {
    #[pyo3(get)]
    pub(crate) original_amount: f64,
    #[pyo3(get)]
    pub(crate) original_amount_exact: String,
    #[pyo3(get)]
    pub(crate) original_currency: String,
    #[pyo3(get)]
    pub(crate) converted_amount: f64,
    #[pyo3(get)]
    pub(crate) converted_amount_exact: String,
    #[pyo3(get)]
    pub(crate) target_currency: String,
    #[pyo3(get)]
    pub(crate) rate: f64,
    #[pyo3(get)]
    pub(crate) rate_exact: String,
    #[pyo3(get)]
    pub(crate) inverse_rate: f64,
    #[pyo3(get)]
    pub(crate) inverse_rate_exact: String,
    #[pyo3(get)]
    pub(crate) rate_at: String,
}

impl From<stateset_core::ConversionResult> for ConversionResult {
    fn from(r: stateset_core::ConversionResult) -> Self {
        let original_amount_exact = r.original_amount.to_string();
        let converted_amount_exact = r.converted_amount.to_string();
        let rate_exact = r.rate.to_string();
        let inverse_rate_exact = r.inverse_rate.to_string();
        Self {
            original_amount: dec_to_f64(&r.original_amount),
            original_amount_exact,
            original_currency: r.original_currency.code().to_string(),
            converted_amount: dec_to_f64(&r.converted_amount),
            converted_amount_exact,
            target_currency: r.target_currency.code().to_string(),
            rate: dec_to_f64(&r.rate),
            rate_exact,
            inverse_rate: dec_to_f64(&r.inverse_rate),
            inverse_rate_exact,
            rate_at: r.rate_at.to_rfc3339(),
        }
    }
}

/// Store currency settings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct StoreCurrencySettings {
    #[pyo3(get)]
    pub(crate) base_currency: String,
    #[pyo3(get)]
    pub(crate) enabled_currencies: Vec<String>,
    #[pyo3(get)]
    pub(crate) auto_convert: bool,
    #[pyo3(get)]
    pub(crate) rounding_mode: String,
}

impl From<stateset_core::StoreCurrencySettings> for StoreCurrencySettings {
    fn from(s: stateset_core::StoreCurrencySettings) -> Self {
        Self {
            base_currency: s.base_currency.code().to_string(),
            enabled_currencies: s.enabled_currencies.iter().map(|c| c.code().to_string()).collect(),
            auto_convert: s.auto_convert,
            rounding_mode: rounding_mode_to_string(&s.rounding_mode),
        }
    }
}

/// Input for setting an exchange rate.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct SetExchangeRateInput {
    #[pyo3(get, set)]
    pub(crate) base_currency: String,
    #[pyo3(get, set)]
    pub(crate) quote_currency: String,
    #[pyo3(get)]
    pub(crate) rate: f64,
    #[pyo3(get)]
    pub(crate) rate_exact: String,
    pub(crate) rate_decimal: Decimal,
    #[pyo3(get, set)]
    pub(crate) source: Option<String>,
}

#[pymethods]
impl SetExchangeRateInput {
    #[new]
    #[pyo3(signature = (base_currency, quote_currency, rate, source=None))]
    fn new(
        base_currency: String,
        quote_currency: String,
        rate: &Bound<'_, PyAny>,
        source: Option<String>,
    ) -> PyResult<Self> {
        let rate_decimal = parse_decimal_any(rate, "rate")?;
        Ok(Self {
            base_currency,
            quote_currency,
            rate: to_f64_result(rate_decimal, "rate")?,
            rate_exact: rate_decimal.to_string(),
            rate_decimal,
            source,
        })
    }

    #[setter]
    fn set_rate(&mut self, value: &Bound<'_, PyAny>) -> PyResult<()> {
        let dec = parse_decimal_any(value, "rate")?;
        self.rate = to_f64_result(dec, "rate")?;
        self.rate_exact = dec.to_string();
        self.rate_decimal = dec;
        Ok(())
    }
}

/// Currency and exchange rate operations.
#[pyclass]
pub struct CurrencyOperations {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl CurrencyOperations {
    /// Get exchange rate between two currencies.
    fn get_rate(
        &self,
        from_currency: String,
        to_currency: String,
    ) -> PyResult<Option<ExchangeRate>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let rate = commerce
            .currency()
            .get_rate(parse_currency(&from_currency)?, parse_currency(&to_currency)?)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get rate: {}", e)))?;

        Ok(rate.map(|r| r.into()))
    }

    /// Get all exchange rates for a base currency.
    fn get_rates_for(&self, base_currency: String) -> PyResult<Vec<ExchangeRate>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let rates = commerce
            .currency()
            .get_rates_for(parse_currency(&base_currency)?)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get rates: {}", e)))?;

        Ok(rates.into_iter().map(|r| r.into()).collect())
    }

    /// List exchange rates with optional filtering.
    #[pyo3(signature = (base_currency=None, quote_currency=None))]
    fn list_rates(
        &self,
        base_currency: Option<String>,
        quote_currency: Option<String>,
    ) -> PyResult<Vec<ExchangeRate>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let base = match base_currency {
            Some(c) => Some(parse_currency(&c)?),
            None => None,
        };
        let quote = match quote_currency {
            Some(c) => Some(parse_currency(&c)?),
            None => None,
        };

        let rates = commerce
            .currency()
            .list_rates(stateset_core::ExchangeRateFilter {
                base_currency: base,
                quote_currency: quote,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list rates: {}", e)))?;

        Ok(rates.into_iter().map(|r| r.into()).collect())
    }

    /// Set an exchange rate.
    #[pyo3(signature = (base_currency, quote_currency, rate, source=None))]
    fn set_rate(
        &self,
        base_currency: String,
        quote_currency: String,
        rate: &Bound<'_, PyAny>,
        source: Option<String>,
    ) -> PyResult<ExchangeRate> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let rate_dec = parse_decimal_any(rate, "exchange rate")?;

        let rate = commerce
            .currency()
            .set_rate(stateset_core::SetExchangeRate {
                base_currency: parse_currency(&base_currency)?,
                quote_currency: parse_currency(&quote_currency)?,
                rate: rate_dec,
                source,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to set rate: {}", e)))?;

        Ok(rate.into())
    }

    /// Set multiple exchange rates.
    fn set_rates(&self, rates: Vec<SetExchangeRateInput>) -> PyResult<Vec<ExchangeRate>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let mut inputs = Vec::with_capacity(rates.len());
        for r in rates {
            inputs.push(stateset_core::SetExchangeRate {
                base_currency: parse_currency(&r.base_currency)?,
                quote_currency: parse_currency(&r.quote_currency)?,
                rate: r.rate_decimal,
                source: r.source,
            });
        }

        let results = commerce
            .currency()
            .set_rates(inputs)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to set rates: {}", e)))?;

        Ok(results.into_iter().map(|r| r.into()).collect())
    }

    /// Delete an exchange rate by ID.
    fn delete_rate(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        commerce
            .currency()
            .delete_rate(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete rate: {}", e)))?;

        Ok(())
    }

    /// Convert an amount from one currency to another.
    fn convert(
        &self,
        from_currency: String,
        to_currency: String,
        amount: &Bound<'_, PyAny>,
    ) -> PyResult<ConversionResult> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let amount_dec = parse_decimal_any(amount, "amount")?;

        let result = commerce
            .currency()
            .convert(stateset_core::ConvertCurrency {
                from: parse_currency(&from_currency)?,
                to: parse_currency(&to_currency)?,
                amount: amount_dec,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to convert currency: {}", e)))?;

        Ok(result.into())
    }

    /// Get store currency settings.
    fn get_settings(&self) -> PyResult<StoreCurrencySettings> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let settings = commerce
            .currency()
            .get_settings()
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get settings: {}", e)))?;

        Ok(settings.into())
    }

    /// Update store currency settings.
    #[pyo3(signature = (base_currency, enabled_currencies, auto_convert=None, rounding_mode=None))]
    fn update_settings(
        &self,
        base_currency: String,
        enabled_currencies: Vec<String>,
        auto_convert: Option<bool>,
        rounding_mode: Option<String>,
    ) -> PyResult<StoreCurrencySettings> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let mut enabled = Vec::with_capacity(enabled_currencies.len());
        for c in &enabled_currencies {
            enabled.push(parse_currency(c)?);
        }

        let settings = commerce
            .currency()
            .update_settings(stateset_core::StoreCurrencySettings {
                base_currency: parse_currency(&base_currency)?,
                enabled_currencies: enabled,
                auto_convert: auto_convert.unwrap_or(true),
                rounding_mode: rounding_mode
                    .as_deref()
                    .map(parse_rounding_mode)
                    .transpose()?
                    .unwrap_or_default(),
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update settings: {}", e)))?;

        Ok(settings.into())
    }

    /// Set the store's base currency.
    fn set_base_currency(&self, currency_code: String) -> PyResult<StoreCurrencySettings> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let settings = commerce
            .currency()
            .set_base_currency(parse_currency(&currency_code)?)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to set base currency: {}", e)))?;

        Ok(settings.into())
    }

    /// Enable currencies for the store.
    fn enable_currencies(&self, currency_codes: Vec<String>) -> PyResult<StoreCurrencySettings> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let mut currencies = Vec::with_capacity(currency_codes.len());
        for c in &currency_codes {
            currencies.push(parse_currency(c)?);
        }

        let settings = commerce
            .currency()
            .enable_currencies(currencies)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to enable currencies: {}", e)))?;

        Ok(settings.into())
    }

    /// Check if a currency is enabled for the store.
    fn is_enabled(&self, currency_code: String) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        commerce
            .currency()
            .is_enabled(parse_currency(&currency_code)?)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to check currency: {}", e)))
    }

    /// Get the store's base currency code.
    fn base_currency(&self) -> PyResult<String> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let currency = commerce
            .currency()
            .base_currency()
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get base currency: {}", e)))?;

        Ok(currency.code().to_string())
    }

    /// Get enabled currency codes.
    fn enabled_currencies(&self) -> PyResult<Vec<String>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let currencies = commerce.currency().enabled_currencies().map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get enabled currencies: {}", e))
        })?;

        Ok(currencies.iter().map(|c| c.code().to_string()).collect())
    }

    /// Format an amount with currency symbol.
    /// How many decimal places this currency permits.
    ///
    /// The engine refuses an amount with more places than this, so a caller
    /// formatting or validating money needs the number rather than assuming
    /// two: JPY, KRW and VND have none, BTC and ETH have eight.
    fn decimal_places(&self, currency_code: String) -> PyResult<u8> {
        Ok(parse_currency(&currency_code)?.decimal_places())
    }

    fn format(&self, amount: &Bound<'_, PyAny>, currency_code: String) -> PyResult<String> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let amount_dec = parse_decimal_any(amount, "amount")?;

        Ok(commerce.currency().format(amount_dec, parse_currency(&currency_code)?))
    }

    /// Convert an exact decimal amount string between currencies, returning an exact decimal string.
    fn convert_amount(
        &self,
        amount: String,
        from_currency: String,
        to_currency: String,
    ) -> PyResult<String> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let amt = parse_decimal_py(&amount, "amount")?;
        let from_cur = parse_currency(&from_currency)?;
        let to_cur = parse_currency(&to_currency)?;
        let converted = commerce.currency().convert_amount(amt, from_cur, to_cur).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to convert currency amount: {}", e))
        })?;
        Ok(converted.to_string())
    }
}
