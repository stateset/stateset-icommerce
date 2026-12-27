#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Fixed Assets  (money as exact decimal STRINGS, dates as ISO strings)
// ============================================================================

/// A recorded asset disposal. Money values are exact decimal strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct AssetDisposal {
    /// ISO date (YYYY-MM-DD)
    #[pyo3(get)]
    pub(crate) disposal_date: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) proceeds: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) book_value_at_disposal: String,
    /// Exact decimal string: proceeds - book value
    #[pyo3(get)]
    pub(crate) gain_loss: String,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
}

impl From<stateset_core::AssetDisposal> for AssetDisposal {
    fn from(d: stateset_core::AssetDisposal) -> Self {
        Self {
            disposal_date: d.disposal_date.to_string(),
            proceeds: d.proceeds.to_string(),
            book_value_at_disposal: d.book_value_at_disposal.to_string(),
            gain_loss: d.gain_loss.to_string(),
            notes: d.notes,
        }
    }
}

/// A fixed asset. Money values are exact decimal strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct FixedAsset {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) asset_number: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) description: Option<String>,
    #[pyo3(get)]
    pub(crate) category: String,
    /// ISO date (YYYY-MM-DD)
    #[pyo3(get)]
    pub(crate) acquisition_date: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) acquisition_cost: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) salvage_value: String,
    #[pyo3(get)]
    pub(crate) useful_life_months: u32,
    /// straight_line, declining_balance, units_of_production
    #[pyo3(get)]
    pub(crate) depreciation_method: String,
    /// Set when depreciation_method is declining_balance
    #[pyo3(get)]
    pub(crate) declining_balance_rate: Option<String>,
    /// draft, in_service, fully_depreciated, disposed, written_off
    #[pyo3(get)]
    pub(crate) status: String,
    /// ISO date (YYYY-MM-DD)
    #[pyo3(get)]
    pub(crate) in_service_date: Option<String>,
    #[pyo3(get)]
    pub(crate) location_id: Option<String>,
    #[pyo3(get)]
    pub(crate) asset_account_id: Option<String>,
    #[pyo3(get)]
    pub(crate) accumulated_depreciation_account_id: Option<String>,
    #[pyo3(get)]
    pub(crate) acquisition_offset_account_id: Option<String>,
    #[pyo3(get)]
    pub(crate) disposal_gain_loss_account_id: Option<String>,
    #[pyo3(get)]
    pub(crate) depreciation_expense_account_id: Option<String>,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) accumulated_depreciation: String,
    /// Exact decimal string: acquisition_cost - accumulated_depreciation
    #[pyo3(get)]
    pub(crate) book_value: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) disposal: Option<AssetDisposal>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::FixedAsset> for FixedAsset {
    fn from(a: stateset_core::FixedAsset) -> Self {
        let book_value = a.book_value();
        let (method, rate) = depreciation_method_parts(a.depreciation_method);
        Self {
            id: a.id.to_string(),
            asset_number: a.asset_number,
            name: a.name,
            description: a.description,
            category: format!("{}", a.category),
            acquisition_date: a.acquisition_date.to_string(),
            acquisition_cost: a.acquisition_cost.to_string(),
            salvage_value: a.salvage_value.to_string(),
            useful_life_months: a.useful_life_months,
            depreciation_method: method,
            declining_balance_rate: rate,
            status: format!("{}", a.status),
            in_service_date: a.in_service_date.map(|d| d.to_string()),
            location_id: a.location_id.map(|id| id.to_string()),
            asset_account_id: a.asset_account_id.map(|id| id.to_string()),
            accumulated_depreciation_account_id: a
                .accumulated_depreciation_account_id
                .map(|id| id.to_string()),
            acquisition_offset_account_id: a.acquisition_offset_account_id.map(|id| id.to_string()),
            disposal_gain_loss_account_id: a.disposal_gain_loss_account_id.map(|id| id.to_string()),
            depreciation_expense_account_id: a
                .depreciation_expense_account_id
                .map(|id| id.to_string()),
            accumulated_depreciation: a.accumulated_depreciation.to_string(),
            book_value: book_value.to_string(),
            currency: a.currency.to_string(),
            disposal: a.disposal.map(Into::into),
            created_at: a.created_at.to_rfc3339(),
            updated_at: a.updated_at.to_rfc3339(),
        }
    }
}

/// One period in a depreciation schedule. Money values are decimal strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct DepreciationEntry {
    #[pyo3(get)]
    pub(crate) period: u32,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) amount: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) accumulated: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) book_value: String,
    /// scheduled or posted
    #[pyo3(get)]
    pub(crate) status: String,
}

impl From<stateset_core::DepreciationEntry> for DepreciationEntry {
    fn from(e: stateset_core::DepreciationEntry) -> Self {
        Self {
            period: e.period,
            amount: e.amount.to_string(),
            accumulated: e.accumulated.to_string(),
            book_value: e.book_value.to_string(),
            status: format!("{}", e.status),
        }
    }
}

/// A depreciation schedule for a fixed asset.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct DepreciationSchedule {
    #[pyo3(get)]
    pub(crate) asset_id: String,
    /// straight_line, declining_balance, units_of_production
    #[pyo3(get)]
    pub(crate) method: String,
    /// Set when method is declining_balance
    #[pyo3(get)]
    pub(crate) declining_balance_rate: Option<String>,
    #[pyo3(get)]
    pub(crate) entries: Vec<DepreciationEntry>,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) total_depreciation: String,
}

impl From<stateset_core::DepreciationSchedule> for DepreciationSchedule {
    fn from(s: stateset_core::DepreciationSchedule) -> Self {
        let (method, rate) = depreciation_method_parts(s.method);
        Self {
            asset_id: s.asset_id.to_string(),
            method,
            declining_balance_rate: rate,
            entries: s.entries.into_iter().map(Into::into).collect(),
            total_depreciation: s.total_depreciation.to_string(),
        }
    }
}

/// Fixed asset operations. Money is exchanged as exact decimal strings,
/// dates as ISO strings (YYYY-MM-DD), enums as snake_case strings.
#[pyclass]
pub struct FixedAssets {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl FixedAssets {
    /// Whether the fixed-assets backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.fixed_assets().is_supported())
    }

    /// Create a fixed asset (draft).
    ///
    /// `category` is one of land, building, machinery, equipment, vehicle,
    /// furniture_and_fixtures, computer_hardware, software,
    /// leasehold_improvement, other. `depreciation_method` is straight_line,
    /// declining_balance (requires `declining_balance_rate`), or
    /// units_of_production.
    #[pyo3(signature = (
        name,
        category,
        acquisition_date,
        acquisition_cost,
        salvage_value,
        useful_life_months,
        depreciation_method,
        asset_number=None,
        description=None,
        declining_balance_rate=None,
        in_service_date=None,
        location_id=None,
        asset_account_id=None,
        accumulated_depreciation_account_id=None,
        depreciation_expense_account_id=None,
        currency=None,
        acquisition_offset_account_id=None,
        disposal_gain_loss_account_id=None,
    ))]
    fn create(
        &self,
        name: String,
        category: String,
        acquisition_date: String,
        acquisition_cost: String,
        salvage_value: String,
        useful_life_months: u32,
        depreciation_method: String,
        asset_number: Option<String>,
        description: Option<String>,
        declining_balance_rate: Option<String>,
        in_service_date: Option<String>,
        location_id: Option<String>,
        asset_account_id: Option<String>,
        accumulated_depreciation_account_id: Option<String>,
        depreciation_expense_account_id: Option<String>,
        currency: Option<String>,
        acquisition_offset_account_id: Option<String>,
        disposal_gain_loss_account_id: Option<String>,
    ) -> PyResult<FixedAsset> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let category = category
            .parse::<stateset_core::FixedAssetCategory>()
            .map_err(|_| PyValueError::new_err("Invalid fixed asset category"))?;
        let depreciation_method =
            parse_depreciation_method_py(&depreciation_method, declining_balance_rate.as_deref())?;
        let currency = currency
            .map(|s| {
                s.parse::<CurrencyCode>()
                    .map_err(|_| PyValueError::new_err("Invalid currency code"))
            })
            .transpose()?;
        let asset = commerce
            .fixed_assets()
            .create(stateset_core::CreateFixedAsset {
                asset_number,
                name,
                description,
                category,
                acquisition_date: parse_iso_date_py(&acquisition_date, "acquisition_date")?,
                acquisition_cost: parse_decimal_py(&acquisition_cost, "acquisition_cost")?,
                salvage_value: parse_decimal_py(&salvage_value, "salvage_value")?,
                useful_life_months,
                depreciation_method,
                in_service_date: in_service_date
                    .as_deref()
                    .map(|s| parse_iso_date_py(s, "in_service_date"))
                    .transpose()?,
                location_id: parse_optional_uuid_py(location_id, "location_id")?,
                asset_account_id: parse_optional_uuid_py(asset_account_id, "asset_account_id")?,
                accumulated_depreciation_account_id: parse_optional_uuid_py(
                    accumulated_depreciation_account_id,
                    "accumulated_depreciation_account_id",
                )?,
                acquisition_offset_account_id: parse_optional_uuid_py(
                    acquisition_offset_account_id,
                    "acquisition_offset_account_id",
                )?,
                disposal_gain_loss_account_id: parse_optional_uuid_py(
                    disposal_gain_loss_account_id,
                    "disposal_gain_loss_account_id",
                )?,
                depreciation_expense_account_id: parse_optional_uuid_py(
                    depreciation_expense_account_id,
                    "depreciation_expense_account_id",
                )?,
                currency,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create fixed asset: {}", e)))?;
        Ok(asset.into())
    }

    /// Get a fixed asset by ID.
    fn get(&self, id: String) -> PyResult<Option<FixedAsset>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let asset = commerce
            .fixed_assets()
            .get(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get fixed asset: {}", e)))?;
        Ok(asset.map(Into::into))
    }

    /// List fixed assets matching the filter.
    #[pyo3(signature = (
        category=None,
        status=None,
        location_id=None,
        acquired_from=None,
        acquired_to=None,
        search=None,
        limit=None,
        offset=None,
    ))]
    fn list(
        &self,
        category: Option<String>,
        status: Option<String>,
        location_id: Option<String>,
        acquired_from: Option<String>,
        acquired_to: Option<String>,
        search: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<FixedAsset>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::FixedAssetFilter {
            category: category
                .map(|s| {
                    s.parse::<stateset_core::FixedAssetCategory>()
                        .map_err(|_| PyValueError::new_err("Invalid fixed asset category"))
                })
                .transpose()?,
            status: status
                .map(|s| {
                    s.parse::<stateset_core::FixedAssetStatus>()
                        .map_err(|_| PyValueError::new_err("Invalid fixed asset status"))
                })
                .transpose()?,
            location_id: parse_optional_uuid_py(location_id, "location_id")?,
            acquired_from: acquired_from
                .as_deref()
                .map(|s| parse_iso_date_py(s, "acquired_from"))
                .transpose()?,
            acquired_to: acquired_to
                .as_deref()
                .map(|s| parse_iso_date_py(s, "acquired_to"))
                .transpose()?,
            search,
            limit,
            offset,
            after_cursor: None,
        };
        let assets = commerce
            .fixed_assets()
            .list(filter)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list fixed assets: {}", e)))?;
        Ok(assets.into_iter().map(Into::into).collect())
    }

    /// Update a fixed asset's mutable fields.
    #[pyo3(signature = (
        id,
        name=None,
        description=None,
        category=None,
        salvage_value=None,
        useful_life_months=None,
        in_service_date=None,
        location_id=None,
        asset_account_id=None,
        accumulated_depreciation_account_id=None,
        depreciation_expense_account_id=None,
        acquisition_offset_account_id=None,
        disposal_gain_loss_account_id=None,
    ))]
    fn update(
        &self,
        id: String,
        name: Option<String>,
        description: Option<String>,
        category: Option<String>,
        salvage_value: Option<String>,
        useful_life_months: Option<u32>,
        in_service_date: Option<String>,
        location_id: Option<String>,
        asset_account_id: Option<String>,
        accumulated_depreciation_account_id: Option<String>,
        depreciation_expense_account_id: Option<String>,
        acquisition_offset_account_id: Option<String>,
        disposal_gain_loss_account_id: Option<String>,
    ) -> PyResult<FixedAsset> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let category = category
            .map(|s| {
                s.parse::<stateset_core::FixedAssetCategory>()
                    .map_err(|_| PyValueError::new_err("Invalid fixed asset category"))
            })
            .transpose()?;
        let asset = commerce
            .fixed_assets()
            .update(
                uuid,
                stateset_core::UpdateFixedAsset {
                    name,
                    description,
                    category,
                    salvage_value: salvage_value
                        .as_deref()
                        .map(|s| parse_decimal_py(s, "salvage_value"))
                        .transpose()?,
                    useful_life_months,
                    in_service_date: in_service_date
                        .as_deref()
                        .map(|s| parse_iso_date_py(s, "in_service_date"))
                        .transpose()?,
                    location_id: parse_optional_uuid_py(location_id, "location_id")?,
                    asset_account_id: parse_optional_uuid_py(asset_account_id, "asset_account_id")?,
                    accumulated_depreciation_account_id: parse_optional_uuid_py(
                        accumulated_depreciation_account_id,
                        "accumulated_depreciation_account_id",
                    )?,
                    acquisition_offset_account_id: parse_optional_uuid_py(
                        acquisition_offset_account_id,
                        "acquisition_offset_account_id",
                    )?,
                    disposal_gain_loss_account_id: parse_optional_uuid_py(
                        disposal_gain_loss_account_id,
                        "disposal_gain_loss_account_id",
                    )?,
                    depreciation_expense_account_id: parse_optional_uuid_py(
                        depreciation_expense_account_id,
                        "depreciation_expense_account_id",
                    )?,
                    ..Default::default()
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update fixed asset: {}", e)))?;
        Ok(asset.into())
    }

    /// Place a draft asset in service on the given ISO date (YYYY-MM-DD).
    fn place_in_service(&self, id: String, date: String) -> PyResult<FixedAsset> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let date = parse_iso_date_py(&date, "date")?;
        let asset = commerce.fixed_assets().place_in_service(uuid, date).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to place asset in service: {}", e))
        })?;
        Ok(asset.into())
    }

    /// Dispose of an asset for the given proceeds (exact decimal string),
    /// recording gain/loss. `date` is an ISO date (YYYY-MM-DD); defaults to
    /// today.
    #[pyo3(signature = (id, proceeds, date=None, notes=None))]
    fn dispose(
        &self,
        id: String,
        proceeds: String,
        date: Option<String>,
        notes: Option<String>,
    ) -> PyResult<FixedAsset> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let proceeds = parse_decimal_py(&proceeds, "proceeds")?;
        let date = date
            .as_deref()
            .map(|s| parse_iso_date_py(s, "date"))
            .transpose()?
            .unwrap_or_else(|| chrono::Utc::now().date_naive());
        let asset = commerce.fixed_assets().dispose(uuid, date, proceeds, notes).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to dispose fixed asset: {}", e))
        })?;
        Ok(asset.into())
    }

    /// Write off an asset (disposal with zero proceeds). `date` is an ISO
    /// date (YYYY-MM-DD); defaults to today.
    #[pyo3(signature = (id, date=None, notes=None))]
    fn write_off(
        &self,
        id: String,
        date: Option<String>,
        notes: Option<String>,
    ) -> PyResult<FixedAsset> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let date = date
            .as_deref()
            .map(|s| parse_iso_date_py(s, "date"))
            .transpose()?
            .unwrap_or_else(|| chrono::Utc::now().date_naive());
        let asset = commerce.fixed_assets().write_off(uuid, date, notes).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to write off fixed asset: {}", e))
        })?;
        Ok(asset.into())
    }

    /// Generate and persist the depreciation schedule for an asset.
    fn generate_schedule(&self, id: String) -> PyResult<DepreciationSchedule> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let schedule = commerce
            .fixed_assets()
            .generate_schedule(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to generate schedule: {}", e)))?;
        Ok(schedule.into())
    }

    /// Get the persisted depreciation schedule for an asset, if generated.
    fn get_schedule(&self, id: String) -> PyResult<Option<DepreciationSchedule>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let schedule = commerce
            .fixed_assets()
            .get_schedule(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get schedule: {}", e)))?;
        Ok(schedule.map(Into::into))
    }

    /// Post the next `periods` scheduled depreciation entries.
    fn post_depreciation(&self, id: String, periods: u32) -> PyResult<FixedAsset> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let asset = commerce
            .fixed_assets()
            .post_depreciation(uuid, periods)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to post depreciation: {}", e)))?;
        Ok(asset.into())
    }
}
