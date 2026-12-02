#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Analytics Types
// ============================================================================

fn parse_time_period(period: &str) -> PyResult<stateset_core::TimePeriod> {
    match period.to_lowercase().as_str() {
        "today" => Ok(stateset_core::TimePeriod::Today),
        "yesterday" => Ok(stateset_core::TimePeriod::Yesterday),
        "last7days" | "last_7_days" => Ok(stateset_core::TimePeriod::Last7Days),
        "last30days" | "last_30_days" => Ok(stateset_core::TimePeriod::Last30Days),
        "this_month" | "thismonth" => Ok(stateset_core::TimePeriod::ThisMonth),
        "last_month" | "lastmonth" => Ok(stateset_core::TimePeriod::LastMonth),
        "this_quarter" | "thisquarter" => Ok(stateset_core::TimePeriod::ThisQuarter),
        "last_quarter" | "lastquarter" => Ok(stateset_core::TimePeriod::LastQuarter),
        "this_year" | "thisyear" => Ok(stateset_core::TimePeriod::ThisYear),
        "last_year" | "lastyear" => Ok(stateset_core::TimePeriod::LastYear),
        "all_time" | "alltime" | "all" => Ok(stateset_core::TimePeriod::AllTime),
        other => Err(unknown_variant(
            "period",
            other,
            &[
                "today",
                "yesterday",
                "last7days",
                "last_7_days",
                "last30days",
                "last_30_days",
                "this_month",
                "thismonth",
                "last_month",
                "lastmonth",
                "this_quarter",
                "thisquarter",
                "last_quarter",
                "lastquarter",
                "this_year",
                "thisyear",
                "last_year",
                "lastyear",
                "all_time",
                "alltime",
                "all",
            ],
        )),
    }
}

fn parse_time_granularity(granularity: &str) -> PyResult<stateset_core::TimeGranularity> {
    match granularity.to_lowercase().as_str() {
        "hour" | "hourly" => Ok(stateset_core::TimeGranularity::Hour),
        "day" | "daily" => Ok(stateset_core::TimeGranularity::Day),
        "week" | "weekly" => Ok(stateset_core::TimeGranularity::Week),
        "month" | "monthly" => Ok(stateset_core::TimeGranularity::Month),
        "quarter" | "quarterly" => Ok(stateset_core::TimeGranularity::Quarter),
        "year" | "yearly" => Ok(stateset_core::TimeGranularity::Year),
        other => Err(unknown_variant(
            "granularity",
            other,
            &[
                "hour",
                "hourly",
                "day",
                "daily",
                "week",
                "weekly",
                "month",
                "monthly",
                "quarter",
                "quarterly",
                "year",
                "yearly",
            ],
        )),
    }
}

fn build_analytics_query(
    period: Option<String>,
    granularity: Option<String>,
    limit: Option<u32>,
) -> PyResult<stateset_core::AnalyticsQuery> {
    let mut q = stateset_core::AnalyticsQuery::new();
    if let Some(p) = period {
        q = q.period(parse_time_period(&p)?);
    }
    if let Some(g) = granularity {
        q = q.granularity(parse_time_granularity(&g)?);
    }
    if let Some(l) = limit {
        q = q.limit(l);
    }
    Ok(q)
}

/// Sales summary metrics.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct SalesSummary {
    #[pyo3(get)]
    pub(crate) total_revenue: f64,
    #[pyo3(get)]
    pub(crate) total_revenue_exact: String,
    #[pyo3(get)]
    pub(crate) order_count: u32,
    #[pyo3(get)]
    pub(crate) average_order_value: f64,
    #[pyo3(get)]
    pub(crate) average_order_value_exact: String,
    #[pyo3(get)]
    pub(crate) items_sold: u32,
    #[pyo3(get)]
    pub(crate) unique_customers: u32,
}

impl From<stateset_core::SalesSummary> for SalesSummary {
    fn from(s: stateset_core::SalesSummary) -> Self {
        let total_revenue_exact = s.total_revenue.to_string();
        let average_order_value_exact = s.average_order_value.to_string();
        Self {
            total_revenue: dec_to_f64(&s.total_revenue),
            total_revenue_exact,
            order_count: s.order_count as u32,
            average_order_value: dec_to_f64(&s.average_order_value),
            average_order_value_exact,
            items_sold: s.items_sold as u32,
            unique_customers: s.unique_customers as u32,
        }
    }
}

/// Revenue metrics grouped by time period.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct RevenueByPeriod {
    #[pyo3(get)]
    pub(crate) period: String,
    #[pyo3(get)]
    pub(crate) revenue: f64,
    #[pyo3(get)]
    pub(crate) revenue_exact: String,
    #[pyo3(get)]
    pub(crate) order_count: u32,
    #[pyo3(get)]
    pub(crate) period_start: String,
}

impl From<stateset_core::RevenueByPeriod> for RevenueByPeriod {
    fn from(r: stateset_core::RevenueByPeriod) -> Self {
        let revenue_exact = r.revenue.to_string();
        Self {
            period: r.period,
            revenue: dec_to_f64(&r.revenue),
            revenue_exact,
            order_count: r.order_count as u32,
            period_start: r.period_start.to_rfc3339(),
        }
    }
}

/// Top selling product metrics.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct TopProduct {
    #[pyo3(get)]
    pub(crate) product_id: Option<String>,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) units_sold: u32,
    #[pyo3(get)]
    pub(crate) revenue: f64,
    #[pyo3(get)]
    pub(crate) revenue_exact: String,
    #[pyo3(get)]
    pub(crate) order_count: u32,
}

impl From<stateset_core::TopProduct> for TopProduct {
    fn from(p: stateset_core::TopProduct) -> Self {
        let revenue_exact = p.revenue.to_string();
        Self {
            product_id: p.product_id.map(|id| id.to_string()),
            sku: p.sku,
            name: p.name,
            units_sold: p.units_sold as u32,
            revenue: dec_to_f64(&p.revenue),
            revenue_exact,
            order_count: p.order_count as u32,
        }
    }
}

/// Product performance with period comparison.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ProductPerformance {
    #[pyo3(get)]
    pub(crate) product_id: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) units_sold: u32,
    #[pyo3(get)]
    pub(crate) revenue: f64,
    #[pyo3(get)]
    pub(crate) revenue_exact: String,
    #[pyo3(get)]
    pub(crate) previous_units_sold: u32,
    #[pyo3(get)]
    pub(crate) previous_revenue: f64,
    #[pyo3(get)]
    pub(crate) previous_revenue_exact: String,
    #[pyo3(get)]
    pub(crate) units_growth_percent: f64,
    #[pyo3(get)]
    pub(crate) units_growth_percent_exact: String,
    #[pyo3(get)]
    pub(crate) revenue_growth_percent: f64,
    #[pyo3(get)]
    pub(crate) revenue_growth_percent_exact: String,
}

impl From<stateset_core::ProductPerformance> for ProductPerformance {
    fn from(p: stateset_core::ProductPerformance) -> Self {
        let revenue_exact = p.revenue.to_string();
        let previous_revenue_exact = p.previous_revenue.to_string();
        let units_growth_percent_exact = p.units_growth_percent.to_string();
        let revenue_growth_percent_exact = p.revenue_growth_percent.to_string();
        Self {
            product_id: p.product_id.to_string(),
            sku: p.sku,
            name: p.name,
            units_sold: p.units_sold as u32,
            revenue: dec_to_f64(&p.revenue),
            revenue_exact,
            previous_units_sold: p.previous_units_sold as u32,
            previous_revenue: dec_to_f64(&p.previous_revenue),
            previous_revenue_exact,
            units_growth_percent: dec_to_f64(&p.units_growth_percent),
            units_growth_percent_exact,
            revenue_growth_percent: dec_to_f64(&p.revenue_growth_percent),
            revenue_growth_percent_exact,
        }
    }
}

/// Customer segment metrics.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CustomerMetrics {
    #[pyo3(get)]
    pub(crate) total_customers: u32,
    #[pyo3(get)]
    pub(crate) new_customers: u32,
    #[pyo3(get)]
    pub(crate) returning_customers: u32,
    #[pyo3(get)]
    pub(crate) average_lifetime_value: f64,
    #[pyo3(get)]
    pub(crate) average_lifetime_value_exact: String,
    #[pyo3(get)]
    pub(crate) average_orders_per_customer: f64,
}

impl From<stateset_core::CustomerMetrics> for CustomerMetrics {
    fn from(m: stateset_core::CustomerMetrics) -> Self {
        let average_lifetime_value_exact = m.average_lifetime_value.to_string();
        Self {
            total_customers: m.total_customers as u32,
            new_customers: m.new_customers as u32,
            returning_customers: m.returning_customers as u32,
            average_lifetime_value: dec_to_f64(&m.average_lifetime_value),
            average_lifetime_value_exact,
            average_orders_per_customer: dec_to_f64(&m.average_orders_per_customer),
        }
    }
}

/// Top customer by spend.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct TopCustomer {
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) email: String,
    #[pyo3(get)]
    pub(crate) order_count: u32,
    #[pyo3(get)]
    pub(crate) total_spent: f64,
    #[pyo3(get)]
    pub(crate) total_spent_exact: String,
    #[pyo3(get)]
    pub(crate) average_order_value: f64,
    #[pyo3(get)]
    pub(crate) average_order_value_exact: String,
}

impl From<stateset_core::TopCustomer> for TopCustomer {
    fn from(c: stateset_core::TopCustomer) -> Self {
        let total_spent_exact = c.total_spent.to_string();
        let average_order_value_exact = c.average_order_value.to_string();
        Self {
            customer_id: c.customer_id.to_string(),
            name: c.name,
            email: c.email,
            order_count: c.order_count as u32,
            total_spent: dec_to_f64(&c.total_spent),
            total_spent_exact,
            average_order_value: dec_to_f64(&c.average_order_value),
            average_order_value_exact,
        }
    }
}

/// Inventory health summary.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct InventoryHealth {
    #[pyo3(get)]
    pub(crate) total_skus: u32,
    #[pyo3(get)]
    pub(crate) in_stock_skus: u32,
    #[pyo3(get)]
    pub(crate) low_stock_skus: u32,
    #[pyo3(get)]
    pub(crate) out_of_stock_skus: u32,
    #[pyo3(get)]
    pub(crate) total_value: f64,
    #[pyo3(get)]
    pub(crate) total_value_exact: String,
}

impl From<stateset_core::InventoryHealth> for InventoryHealth {
    fn from(h: stateset_core::InventoryHealth) -> Self {
        let total_value_exact = h.total_value.to_string();
        Self {
            total_skus: h.total_skus as u32,
            in_stock_skus: h.in_stock_skus as u32,
            low_stock_skus: h.low_stock_skus as u32,
            out_of_stock_skus: h.out_of_stock_skus as u32,
            total_value: dec_to_f64(&h.total_value),
            total_value_exact,
        }
    }
}

/// Low stock item.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct LowStockItem {
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) on_hand: f64,
    #[pyo3(get)]
    pub(crate) allocated: f64,
    #[pyo3(get)]
    pub(crate) available: f64,
    #[pyo3(get)]
    pub(crate) reorder_point: Option<f64>,
    #[pyo3(get)]
    pub(crate) average_daily_sales: Option<f64>,
    #[pyo3(get)]
    pub(crate) days_of_stock: Option<f64>,
}

impl From<stateset_core::LowStockItem> for LowStockItem {
    fn from(i: stateset_core::LowStockItem) -> Self {
        Self {
            sku: i.sku,
            name: i.name,
            on_hand: dec_to_f64(&i.on_hand),
            allocated: dec_to_f64(&i.allocated),
            available: dec_to_f64(&i.available),
            reorder_point: i.reorder_point.as_ref().map(dec_to_f64),
            average_daily_sales: i.average_daily_sales.as_ref().map(dec_to_f64),
            days_of_stock: i.days_of_stock.as_ref().map(dec_to_f64),
        }
    }
}

/// Inventory movement summary.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct InventoryMovement {
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) units_sold: u32,
    #[pyo3(get)]
    pub(crate) units_received: u32,
    #[pyo3(get)]
    pub(crate) units_returned: u32,
    #[pyo3(get)]
    pub(crate) units_adjusted: i32,
    #[pyo3(get)]
    pub(crate) net_change: i32,
}

impl From<stateset_core::InventoryMovement> for InventoryMovement {
    fn from(m: stateset_core::InventoryMovement) -> Self {
        Self {
            sku: m.sku,
            name: m.name,
            units_sold: m.units_sold as u32,
            units_received: m.units_received as u32,
            units_returned: m.units_returned as u32,
            units_adjusted: m.units_adjusted as i32,
            net_change: m.net_change as i32,
        }
    }
}

/// Order status breakdown.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct OrderStatusBreakdown {
    #[pyo3(get)]
    pub(crate) pending: u32,
    #[pyo3(get)]
    pub(crate) confirmed: u32,
    #[pyo3(get)]
    pub(crate) processing: u32,
    #[pyo3(get)]
    pub(crate) shipped: u32,
    #[pyo3(get)]
    pub(crate) delivered: u32,
    #[pyo3(get)]
    pub(crate) cancelled: u32,
    #[pyo3(get)]
    pub(crate) refunded: u32,
}

impl From<stateset_core::OrderStatusBreakdown> for OrderStatusBreakdown {
    fn from(b: stateset_core::OrderStatusBreakdown) -> Self {
        Self {
            pending: b.pending as u32,
            confirmed: b.confirmed as u32,
            processing: b.processing as u32,
            shipped: b.shipped as u32,
            delivered: b.delivered as u32,
            cancelled: b.cancelled as u32,
            refunded: b.refunded as u32,
        }
    }
}

/// Order fulfillment metrics.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct FulfillmentMetrics {
    #[pyo3(get)]
    pub(crate) avg_time_to_ship_hours: Option<f64>,
    #[pyo3(get)]
    pub(crate) avg_time_to_deliver_hours: Option<f64>,
    #[pyo3(get)]
    pub(crate) on_time_shipping_percent: Option<f64>,
    #[pyo3(get)]
    pub(crate) on_time_shipping_percent_exact: Option<String>,
    #[pyo3(get)]
    pub(crate) on_time_delivery_percent: Option<f64>,
    #[pyo3(get)]
    pub(crate) on_time_delivery_percent_exact: Option<String>,
    #[pyo3(get)]
    pub(crate) shipped_today: u32,
    #[pyo3(get)]
    pub(crate) awaiting_shipment: u32,
}

impl From<stateset_core::FulfillmentMetrics> for FulfillmentMetrics {
    fn from(m: stateset_core::FulfillmentMetrics) -> Self {
        let on_time_shipping_percent_exact =
            m.on_time_shipping_percent.map(|value| value.to_string());
        let on_time_delivery_percent_exact =
            m.on_time_delivery_percent.map(|value| value.to_string());
        Self {
            avg_time_to_ship_hours: m.avg_time_to_ship_hours.as_ref().map(dec_to_f64),
            avg_time_to_deliver_hours: m.avg_time_to_deliver_hours.as_ref().map(dec_to_f64),
            on_time_shipping_percent: m.on_time_shipping_percent.as_ref().map(dec_to_f64),
            on_time_shipping_percent_exact,
            on_time_delivery_percent: m.on_time_delivery_percent.as_ref().map(dec_to_f64),
            on_time_delivery_percent_exact,
            shipped_today: m.shipped_today as u32,
            awaiting_shipment: m.awaiting_shipment as u32,
        }
    }
}

/// Return metrics.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ReturnMetrics {
    #[pyo3(get)]
    pub(crate) total_returns: u32,
    #[pyo3(get)]
    pub(crate) return_rate_percent: f64,
    #[pyo3(get)]
    pub(crate) return_rate_percent_exact: String,
    #[pyo3(get)]
    pub(crate) total_refunded: f64,
    #[pyo3(get)]
    pub(crate) total_refunded_exact: String,
}

impl From<stateset_core::ReturnMetrics> for ReturnMetrics {
    fn from(m: stateset_core::ReturnMetrics) -> Self {
        let return_rate_percent_exact = m.return_rate_percent.to_string();
        let total_refunded_exact = m.total_refunded.to_string();
        Self {
            total_returns: m.total_returns as u32,
            return_rate_percent: dec_to_f64(&m.return_rate_percent),
            return_rate_percent_exact,
            total_refunded: dec_to_f64(&m.total_refunded),
            total_refunded_exact,
        }
    }
}

fn trend_to_string(t: &stateset_core::Trend) -> String {
    match t {
        stateset_core::Trend::Rising => "rising".to_string(),
        stateset_core::Trend::Stable => "stable".to_string(),
        stateset_core::Trend::Falling => "falling".to_string(),
        _ => "unknown".to_string(),
    }
}

/// Demand forecast for a SKU.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct DemandForecast {
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) average_daily_demand: f64,
    #[pyo3(get)]
    pub(crate) forecasted_demand: f64,
    #[pyo3(get)]
    pub(crate) confidence: f64,
    #[pyo3(get)]
    pub(crate) current_stock: f64,
    #[pyo3(get)]
    pub(crate) days_until_stockout: Option<i32>,
    #[pyo3(get)]
    pub(crate) recommended_reorder_qty: Option<f64>,
    #[pyo3(get)]
    pub(crate) trend: String,
}

impl From<stateset_core::DemandForecast> for DemandForecast {
    fn from(f: stateset_core::DemandForecast) -> Self {
        Self {
            sku: f.sku,
            name: f.name,
            average_daily_demand: dec_to_f64(&f.average_daily_demand),
            forecasted_demand: dec_to_f64(&f.forecasted_demand),
            confidence: dec_to_f64(&f.confidence),
            current_stock: dec_to_f64(&f.current_stock),
            days_until_stockout: f.days_until_stockout,
            recommended_reorder_qty: f.recommended_reorder_qty.as_ref().map(dec_to_f64),
            trend: trend_to_string(&f.trend),
        }
    }
}

/// Revenue forecast.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct RevenueForecast {
    #[pyo3(get)]
    pub(crate) period: String,
    #[pyo3(get)]
    pub(crate) forecasted_revenue: f64,
    #[pyo3(get)]
    pub(crate) forecasted_revenue_exact: String,
    #[pyo3(get)]
    pub(crate) lower_bound: f64,
    #[pyo3(get)]
    pub(crate) upper_bound: f64,
    #[pyo3(get)]
    pub(crate) confidence_level: f64,
    #[pyo3(get)]
    pub(crate) based_on_periods: u32,
}

impl From<stateset_core::RevenueForecast> for RevenueForecast {
    fn from(f: stateset_core::RevenueForecast) -> Self {
        let forecasted_revenue_exact = f.forecasted_revenue.to_string();
        Self {
            period: f.period,
            forecasted_revenue: dec_to_f64(&f.forecasted_revenue),
            forecasted_revenue_exact,
            lower_bound: dec_to_f64(&f.lower_bound),
            upper_bound: dec_to_f64(&f.upper_bound),
            confidence_level: dec_to_f64(&f.confidence_level),
            based_on_periods: f.based_on_periods,
        }
    }
}

// ============================================================================
// Analytics API
// ============================================================================

/// Business intelligence and forecasting operations.
#[pyclass]
pub struct Analytics {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Analytics {
    /// Get sales summary.
    #[pyo3(signature = (period=None, limit=None))]
    fn sales_summary(&self, period: Option<String>, limit: Option<u32>) -> PyResult<SalesSummary> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let q = build_analytics_query(period, None, limit)?;
        let summary = commerce
            .analytics()
            .sales_summary(q)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get sales summary: {}", e)))?;

        Ok(summary.into())
    }

    /// Get revenue by period.
    #[pyo3(signature = (period=None, granularity=None))]
    fn revenue_by_period(
        &self,
        period: Option<String>,
        granularity: Option<String>,
    ) -> PyResult<Vec<RevenueByPeriod>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let q = build_analytics_query(period, granularity, None)?;
        let rows = commerce
            .analytics()
            .revenue_by_period(q)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get revenue: {}", e)))?;

        Ok(rows.into_iter().map(|r| r.into()).collect())
    }

    /// Get top selling products.
    #[pyo3(signature = (period=None, limit=None))]
    fn top_products(
        &self,
        period: Option<String>,
        limit: Option<u32>,
    ) -> PyResult<Vec<TopProduct>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let q = build_analytics_query(period, None, limit)?;
        let rows = commerce
            .analytics()
            .top_products(q)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get top products: {}", e)))?;

        Ok(rows.into_iter().map(|p| p.into()).collect())
    }

    /// Get product performance with period comparison.
    #[pyo3(signature = (period=None, limit=None))]
    fn product_performance(
        &self,
        period: Option<String>,
        limit: Option<u32>,
    ) -> PyResult<Vec<ProductPerformance>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let q = build_analytics_query(period, None, limit)?;
        let rows = commerce.analytics().product_performance(q).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get product performance: {}", e))
        })?;

        Ok(rows.into_iter().map(|p| p.into()).collect())
    }

    /// Get customer metrics.
    #[pyo3(signature = (period=None))]
    fn customer_metrics(&self, period: Option<String>) -> PyResult<CustomerMetrics> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let q = build_analytics_query(period, None, None)?;
        let metrics = commerce.analytics().customer_metrics(q).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get customer metrics: {}", e))
        })?;

        Ok(metrics.into())
    }

    /// Get top customers by spend.
    #[pyo3(signature = (period=None, limit=None))]
    fn top_customers(
        &self,
        period: Option<String>,
        limit: Option<u32>,
    ) -> PyResult<Vec<TopCustomer>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let q = build_analytics_query(period, None, limit)?;
        let rows = commerce
            .analytics()
            .top_customers(q)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get top customers: {}", e)))?;

        Ok(rows.into_iter().map(|c| c.into()).collect())
    }

    /// Get inventory health summary.
    fn inventory_health(&self) -> PyResult<InventoryHealth> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let health = commerce.analytics().inventory_health().map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get inventory health: {}", e))
        })?;

        Ok(health.into())
    }

    /// Get low stock items.
    #[pyo3(signature = (threshold=None))]
    fn low_stock_items(&self, threshold: Option<f64>) -> PyResult<Vec<LowStockItem>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let threshold_dec = match threshold {
            Some(v) => Some(
                Decimal::from_f64(v).ok_or_else(|| PyValueError::new_err("Invalid threshold"))?,
            ),
            None => None,
        };

        let rows = commerce.analytics().low_stock_items(threshold_dec).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get low stock items: {}", e))
        })?;

        Ok(rows.into_iter().map(|i| i.into()).collect())
    }

    /// Get inventory movement summary.
    #[pyo3(signature = (period=None))]
    fn inventory_movement(&self, period: Option<String>) -> PyResult<Vec<InventoryMovement>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let q = build_analytics_query(period, None, None)?;
        let rows = commerce.analytics().inventory_movement(q).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get inventory movement: {}", e))
        })?;

        Ok(rows.into_iter().map(|m| m.into()).collect())
    }

    /// Get order status breakdown.
    #[pyo3(signature = (period=None))]
    fn order_status_breakdown(&self, period: Option<String>) -> PyResult<OrderStatusBreakdown> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let q = build_analytics_query(period, None, None)?;
        let breakdown = commerce.analytics().order_status_breakdown(q).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get order status breakdown: {}", e))
        })?;

        Ok(breakdown.into())
    }

    /// Get fulfillment metrics.
    #[pyo3(signature = (period=None))]
    fn fulfillment_metrics(&self, period: Option<String>) -> PyResult<FulfillmentMetrics> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let q = build_analytics_query(period, None, None)?;
        let metrics = commerce.analytics().fulfillment_metrics(q).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get fulfillment metrics: {}", e))
        })?;

        Ok(metrics.into())
    }

    /// Get return metrics.
    #[pyo3(signature = (period=None))]
    fn return_metrics(&self, period: Option<String>) -> PyResult<ReturnMetrics> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let q = build_analytics_query(period, None, None)?;
        let metrics = commerce
            .analytics()
            .return_metrics(q)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get return metrics: {}", e)))?;

        Ok(metrics.into())
    }

    /// Get demand forecast.
    #[pyo3(signature = (skus=None, days_ahead=None))]
    fn demand_forecast(
        &self,
        skus: Option<Vec<String>>,
        days_ahead: Option<u32>,
    ) -> PyResult<Vec<DemandForecast>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let forecasts =
            commerce.analytics().demand_forecast(skus, days_ahead.unwrap_or(30)).map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to get demand forecast: {}", e))
            })?;

        Ok(forecasts.into_iter().map(|f| f.into()).collect())
    }

    /// Get revenue forecast.
    #[pyo3(signature = (periods_ahead=None, granularity=None))]
    fn revenue_forecast(
        &self,
        periods_ahead: Option<u32>,
        granularity: Option<String>,
    ) -> PyResult<Vec<RevenueForecast>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let gran = granularity
            .as_deref()
            .map(parse_time_granularity)
            .transpose()?
            .unwrap_or(stateset_core::TimeGranularity::Month);

        let forecasts =
            commerce.analytics().revenue_forecast(periods_ahead.unwrap_or(3), gran).map_err(
                |e| PyRuntimeError::new_err(format!("Failed to get revenue forecast: {}", e)),
            )?;

        Ok(forecasts.into_iter().map(|f| f.into()).collect())
    }
}
