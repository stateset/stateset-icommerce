//! SQLite analytics repository implementation

use super::map_db_error;
use super::parse_helpers::parse_decimal as parse_decimal_with_context;
use crate::rules::analytics as analytics_rules;
use chrono::{DateTime, Duration, NaiveDate, NaiveTime, Utc};
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::ToSql;
use rust_decimal::Decimal;
use stateset_core::{
    AnalyticsQuery, AnalyticsRepository, CustomerMetrics, DemandForecast, FulfillmentMetrics,
    InventoryHealth, InventoryMovement, LowStockItem, OrderStatusBreakdown, ProductId,
    ProductPerformance, Result, ReturnMetrics, ReturnReasonCount, RevenueByPeriod, RevenueForecast,
    SalesSummary, TimeGranularity, TopCustomer, TopProduct, TopReturnedProduct, Trend,
    validate_batch_size,
};
use uuid::Uuid;

/// SQL expression producing an ISO-8601 week label (`IYYY-"W"IW`, e.g.
/// `2022-W52`) for the `created_at` column, matching Postgres's
/// `to_char(created_at, 'IYYY-"W"IW')`. The ISO year and week are those of the
/// week's Thursday: `-3 days` then the next `weekday 4` yields that Thursday,
/// and the ISO week number is `(day_of_year_of_thursday - 1) / 7 + 1`.
const ISO_WEEK_EXPR: &str = "strftime('%Y', created_at, '-3 days', 'weekday 4') || '-W' || \
     substr('0' || ((strftime('%j', created_at, '-3 days', 'weekday 4') - 1) / 7 + 1), -2, 2)";

#[derive(Debug)]
pub struct SqliteAnalyticsRepository {
    pool: Pool<SqliteConnectionManager>,
}

impl SqliteAnalyticsRepository {
    #[must_use]
    pub const fn new(pool: Pool<SqliteConnectionManager>) -> Self {
        Self { pool }
    }

    fn conn(&self) -> Result<r2d2::PooledConnection<SqliteConnectionManager>> {
        self.pool.get().map_err(|e| stateset_core::CommerceError::DatabaseError(e.to_string()))
    }

    const fn start_of_day(date: NaiveDate) -> DateTime<Utc> {
        DateTime::from_naive_utc_and_offset(date.and_time(NaiveTime::MIN), Utc)
    }

    /// The instants `query` covers, both ends included. See
    /// [`analytics_rules::period_range`].
    fn get_date_range(&self, query: &AnalyticsQuery) -> (DateTime<Utc>, DateTime<Utc>) {
        analytics_rules::period_range(query, Utc::now())
    }
}

/// Exact decimal average of `total` over `count` items; zero when `count <= 0`.
fn decimal_average(total: Decimal, count: i64) -> Decimal {
    if count <= 0 {
        return Decimal::ZERO;
    }
    total.checked_div(Decimal::from(count)).unwrap_or(Decimal::ZERO)
}

fn parse_decimal_value(value: &str, field: &str) -> Result<Decimal> {
    parse_decimal_with_context(value, "analytics", field)
}

impl AnalyticsRepository for SqliteAnalyticsRepository {
    fn get_sales_summary(&self, query: AnalyticsQuery) -> Result<SalesSummary> {
        let conn = self.conn()?;
        let (start, end) = self.get_date_range(&query);
        let start_str = start.to_rfc3339();
        let end_str = end.to_rfc3339();

        // Get current period metrics
        let mut stmt = conn
            .prepare(
                r"
                SELECT
                    decimal_sum(total_amount) as revenue,
                    COUNT(*) as order_count,
                    COUNT(DISTINCT customer_id) as unique_customers
                FROM orders
                WHERE created_at >= ?1 AND created_at <= ?2
                  AND status NOT IN ('cancelled', 'refunded')
                ",
            )
            .map_err(map_db_error)?;

        let (revenue, order_count, unique_customers): (String, i64, i64) = stmt
            .query_row([&start_str, &end_str], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .map_err(map_db_error)?;

        // Get items sold
        let items_sold: i64 = conn
            .query_row(
                r"
                SELECT COALESCE(SUM(oi.quantity), 0)
                FROM order_items oi
                JOIN orders o ON oi.order_id = o.id
                WHERE o.created_at >= ?1 AND o.created_at <= ?2
                  AND o.status NOT IN ('cancelled', 'refunded')
                ",
                [&start_str, &end_str],
                |row| row.get(0),
            )
            .map_err(map_db_error)?;

        let current_revenue = parse_decimal_value(&revenue, "revenue")?;

        // The same length of time, ending where this period starts. Skipped
        // only when the caller says not to compare.
        let (revenue_change_percent, order_count_change_percent) =
            if query.compare_previous == Some(false) {
                (None, None)
            } else {
                let prev_end = start;
                let prev_start = prev_end - (end - start);
                let (prev_revenue, prev_order_count): (String, i64) = conn
                    .query_row(
                        r"
                        SELECT
                            decimal_sum(total_amount) as revenue,
                            COUNT(*) as order_count
                        FROM orders
                        WHERE created_at >= ?1 AND created_at < ?2
                          AND status NOT IN ('cancelled', 'refunded')
                        ",
                        [prev_start.to_rfc3339(), prev_end.to_rfc3339()],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .map_err(map_db_error)?;
                let previous_revenue = parse_decimal_value(&prev_revenue, "previous_revenue")?;
                (
                    analytics_rules::change_percent(current_revenue, previous_revenue),
                    analytics_rules::change_percent(
                        Decimal::from(order_count),
                        Decimal::from(prev_order_count),
                    ),
                )
            };

        Ok(SalesSummary {
            total_revenue: current_revenue,
            order_count: order_count as u64,
            // Exact decimal average: decimal_sum revenue / count, no float SUM.
            average_order_value: decimal_average(current_revenue, order_count),
            items_sold: items_sold as u64,
            unique_customers: unique_customers as u64,
            revenue_change_percent,
            order_count_change_percent,
            period_start: Some(start),
            period_end: Some(end),
        })
    }

    fn get_revenue_by_period(&self, query: AnalyticsQuery) -> Result<Vec<RevenueByPeriod>> {
        let conn = self.conn()?;
        let (start, end) = self.get_date_range(&query);
        let start_str = start.to_rfc3339();
        let end_str = end.to_rfc3339();

        let granularity = query.granularity.unwrap_or(TimeGranularity::Day);
        let period_expr = match granularity {
            TimeGranularity::Hour => "strftime('%Y-%m-%d %H:00', created_at)".to_string(),
            TimeGranularity::Day => "strftime('%Y-%m-%d', created_at)".to_string(),
            TimeGranularity::Week => ISO_WEEK_EXPR.to_string(),
            TimeGranularity::Month => "strftime('%Y-%m', created_at)".to_string(),
            TimeGranularity::Quarter => {
                // SQLite doesn't have a built-in quarter function. Derive it from the month:
                // Q = ((month - 1) / 3) + 1, resulting in 1..=4.
                "strftime('%Y', created_at) || '-Q' || ((CAST(strftime('%m', created_at) AS INTEGER) - 1) / 3 + 1)".to_string()
            }
            TimeGranularity::Year => "strftime('%Y', created_at)".to_string(),
            _ => "strftime('%Y-%m-%d', created_at)".to_string(),
        };

        let mut stmt = conn
            .prepare(&format!(
                r"
                SELECT
                    {period_expr} as period,
                    decimal_sum(total_amount) as revenue,
                    COUNT(*) as order_count,
                    MIN(created_at) as period_start
                FROM orders
                WHERE created_at >= ?1 AND created_at <= ?2
                  AND status NOT IN ('cancelled', 'refunded')
                GROUP BY {period_expr}
                ORDER BY period
                "
            ))
            .map_err(map_db_error)?;

        let rows = stmt
            .query_map([&start_str, &end_str], |row| {
                let period: String = row.get(0)?;
                let revenue: String = row.get(1)?;
                let order_count: i64 = row.get(2)?;
                let period_start: String = row.get(3)?;
                Ok((period, revenue, order_count, period_start))
            })
            .map_err(map_db_error)?;

        let mut results = Vec::new();
        for row in rows {
            let (period, revenue, order_count, period_start) = row.map_err(map_db_error)?;
            let revenue = parse_decimal_value(&revenue, "revenue")?;
            results.push(RevenueByPeriod {
                period,
                revenue,
                order_count: order_count as u64,
                period_start: DateTime::parse_from_rfc3339(&period_start)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or(start),
            });
        }

        Ok(results)
    }

    fn get_top_products(&self, query: AnalyticsQuery) -> Result<Vec<TopProduct>> {
        let conn = self.conn()?;
        let (start, end) = self.get_date_range(&query);
        let start_str = start.to_rfc3339();
        let end_str = end.to_rfc3339();
        let limit =
            usize::try_from(query.limit.unwrap_or(10).min(super::MAX_LIST_LIMIT)).unwrap_or(10);

        // `decimal_sum` returns TEXT, so sorting in SQL would order revenue
        // lexicographically ("90" > "1000"). Sort exact Decimals in Rust before
        // truncating to `limit`, and compute average_price with exact Decimal
        // division instead of SQLite's float AVG().
        let mut stmt = conn
            .prepare(
                r"
                SELECT
                    MAX(oi.product_id) as product_id,
                    oi.sku,
                    MAX(oi.name) as name,
                    SUM(oi.quantity) as units_sold,
                    decimal_sum(oi.total) as revenue,
                    COUNT(DISTINCT oi.order_id) as order_count,
                    decimal_sum(oi.unit_price) as unit_price_sum,
                    COUNT(oi.unit_price) as line_count
                FROM order_items oi
                JOIN orders o ON oi.order_id = o.id
                WHERE o.created_at >= ?1 AND o.created_at <= ?2
                  AND o.status NOT IN ('cancelled', 'refunded')
                GROUP BY oi.sku
                ",
            )
            .map_err(map_db_error)?;

        let rows = stmt
            .query_map([&start_str, &end_str], |row| {
                let product_id: Option<String> = row.get(0)?;
                let sku: String = row.get(1)?;
                let name: String = row.get(2)?;
                let units_sold: i64 = row.get(3)?;
                let revenue: String = row.get(4)?;
                let order_count: i64 = row.get(5)?;
                let unit_price_sum: String = row.get(6)?;
                let line_count: i64 = row.get(7)?;
                Ok((
                    product_id,
                    sku,
                    name,
                    units_sold,
                    revenue,
                    order_count,
                    unit_price_sum,
                    line_count,
                ))
            })
            .map_err(map_db_error)?;

        let mut results = Vec::new();
        for row in rows {
            let (
                product_id,
                sku,
                name,
                units_sold,
                revenue,
                order_count,
                unit_price_sum,
                line_count,
            ) = row.map_err(map_db_error)?;
            let revenue = parse_decimal_value(&revenue, "revenue")?;
            let unit_price_sum = parse_decimal_value(&unit_price_sum, "unit_price_sum")?;
            let average_price = decimal_average(unit_price_sum, line_count);
            results.push(TopProduct {
                product_id: product_id.and_then(|s| Uuid::parse_str(&s).ok().map(ProductId::from)),
                sku,
                name,
                units_sold: units_sold as u64,
                revenue,
                order_count: order_count as u64,
                average_price,
            });
        }

        results.sort_by(|a, b| b.revenue.cmp(&a.revenue).then_with(|| a.sku.cmp(&b.sku)));
        results.truncate(limit);

        Ok(results)
    }

    fn get_product_performance(&self, query: AnalyticsQuery) -> Result<Vec<ProductPerformance>> {
        let (start, end) = self.get_date_range(&query);
        let prev_end = start;
        let prev_start = prev_end - (end - start);
        let prev_start_str = prev_start.to_rfc3339();
        let prev_end_str = prev_end.to_rfc3339();

        let top_products = self.get_top_products(query)?;
        if top_products.is_empty() {
            return Ok(Vec::new());
        }

        let conn = self.conn()?;
        let mut prev_by_sku = std::collections::HashMap::<String, (u64, Decimal)>::new();
        let mut stmt = conn
            .prepare(
                r"
                SELECT
                    oi.sku,
                    SUM(oi.quantity) as units_sold,
                    decimal_sum(oi.total) as revenue
                FROM order_items oi
                JOIN orders o ON oi.order_id = o.id
                WHERE o.created_at >= ?1 AND o.created_at < ?2
                  AND o.status NOT IN ('cancelled', 'refunded')
                GROUP BY oi.sku
                ",
            )
            .map_err(map_db_error)?;

        let prev_rows = stmt
            .query_map([&prev_start_str, &prev_end_str], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, String>(2)?))
            })
            .map_err(map_db_error)?;
        for row in prev_rows {
            let (sku, units, rev_str) = row.map_err(map_db_error)?;
            let rev = parse_decimal_value(&rev_str, "previous_revenue")?;
            prev_by_sku.insert(sku, (units.max(0) as u64, rev));
        }

        Ok(top_products
            .into_iter()
            .map(|p| {
                let (previous_units_sold, previous_revenue) =
                    prev_by_sku.get(&p.sku).copied().unwrap_or((0, Decimal::ZERO));
                let units_growth_percent = analytics_rules::change_percent(
                    Decimal::from(p.units_sold),
                    Decimal::from(previous_units_sold),
                )
                .unwrap_or(Decimal::ZERO);
                let revenue_growth_percent =
                    analytics_rules::change_percent(p.revenue, previous_revenue)
                        .unwrap_or(Decimal::ZERO);
                ProductPerformance {
                    product_id: p.product_id.unwrap_or_default(),
                    sku: p.sku,
                    name: p.name,
                    units_sold: p.units_sold,
                    revenue: p.revenue,
                    previous_units_sold,
                    previous_revenue,
                    units_growth_percent,
                    revenue_growth_percent,
                }
            })
            .collect())
    }

    fn get_customer_metrics(&self, query: AnalyticsQuery) -> Result<CustomerMetrics> {
        let conn = self.conn()?;
        let (start, end) = self.get_date_range(&query);
        let start_str = start.to_rfc3339();
        let end_str = end.to_rfc3339();

        // Total customers
        let total_customers: i64 = conn
            .query_row("SELECT COUNT(*) FROM customers", [], |row| row.get(0))
            .map_err(map_db_error)?;

        // New customers in period
        let new_customers: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM customers WHERE created_at >= ?1 AND created_at <= ?2",
                [&start_str, &end_str],
                |row| row.get(0),
            )
            .map_err(map_db_error)?;

        // Returning customers (more than 1 non-cancelled, non-refunded order)
        let returning_customers: i64 = conn
            .query_row(
                r"
                SELECT COUNT(*) FROM (
                    SELECT customer_id FROM orders
                    WHERE status NOT IN ('cancelled', 'refunded')
                    GROUP BY customer_id
                    HAVING COUNT(*) > 1
                )
                ",
                [],
                |row| row.get(0),
            )
            .map_err(map_db_error)?;

        // Average lifetime value and average orders per purchasing customer
        // computed with exact decimal division (no SQLite float AVG/SUM).
        let (ltv_revenue, ltv_customers, total_valid_orders): (String, i64, i64) = conn
            .query_row(
                r"
                SELECT decimal_sum(total_amount), COUNT(DISTINCT customer_id), COUNT(*)
                FROM orders
                WHERE status NOT IN ('cancelled', 'refunded')
                ",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .map_err(map_db_error)?;

        let average_lifetime_value =
            decimal_average(parse_decimal_value(&ltv_revenue, "lifetime_revenue")?, ltv_customers);
        let average_orders_per_customer =
            decimal_average(Decimal::from(total_valid_orders), ltv_customers);

        Ok(CustomerMetrics {
            total_customers: total_customers as u64,
            new_customers: new_customers as u64,
            returning_customers: returning_customers as u64,
            average_lifetime_value,
            average_orders_per_customer,
            retention_rate_percent: None,
        })
    }

    fn get_top_customers(&self, query: AnalyticsQuery) -> Result<Vec<TopCustomer>> {
        let conn = self.conn()?;
        let (start, end) = self.get_date_range(&query);
        let start_str = start.to_rfc3339();
        let end_str = end.to_rfc3339();
        let limit =
            usize::try_from(query.limit.unwrap_or(10).min(super::MAX_LIST_LIMIT)).unwrap_or(10);

        // `decimal_sum` returns TEXT, so sort exact Decimals in Rust before
        // truncating to `limit`.
        let mut stmt = conn
            .prepare(
                r"
                SELECT
                    c.id,
                    c.email,
                    COALESCE(c.first_name || ' ' || c.last_name, c.email) as name,
                    decimal_sum(o.total_amount) as total_spent,
                    COUNT(o.id) as order_count,
                    MIN(o.created_at) as first_order,
                    MAX(o.created_at) as last_order
                FROM customers c
                LEFT JOIN orders o ON c.id = o.customer_id
                    AND o.status NOT IN ('cancelled', 'refunded')
                    AND o.created_at >= ?1 AND o.created_at <= ?2
                GROUP BY c.id
                ",
            )
            .map_err(map_db_error)?;

        let rows = stmt
            .query_map([&start_str, &end_str], |row| {
                let id: String = row.get(0)?;
                let email: String = row.get(1)?;
                let name: String = row.get(2)?;
                let total_spent: String = row.get(3)?;
                let order_count: i64 = row.get(4)?;
                let first_order: Option<String> = row.get(5)?;
                let last_order: Option<String> = row.get(6)?;
                Ok((id, email, name, total_spent, order_count, first_order, last_order))
            })
            .map_err(map_db_error)?;

        let mut results = Vec::new();
        for row in rows {
            let (id, email, name, total_spent, order_count, first_order, last_order) =
                row.map_err(map_db_error)?;
            let total_spent = parse_decimal_value(&total_spent, "total_spent")?;
            let average_order_value = decimal_average(total_spent, order_count);
            results.push(TopCustomer {
                customer_id: Uuid::parse_str(&id).unwrap_or_default(),
                email,
                name,
                total_spent,
                order_count: order_count as u64,
                average_order_value,
                first_order_date: first_order
                    .and_then(|s| DateTime::parse_from_rfc3339(&s).ok())
                    .map(|dt| dt.with_timezone(&Utc)),
                last_order_date: last_order
                    .and_then(|s| DateTime::parse_from_rfc3339(&s).ok())
                    .map(|dt| dt.with_timezone(&Utc)),
            });
        }

        results.sort_by(|a, b| {
            b.total_spent.cmp(&a.total_spent).then_with(|| a.customer_id.cmp(&b.customer_id))
        });
        results.truncate(limit);

        Ok(results)
    }

    fn get_inventory_health(&self) -> Result<InventoryHealth> {
        let conn = self.conn()?;

        let mut total_skus = 0_u64;
        let mut in_stock = 0_u64;
        let mut low_stock = 0_u64;
        let mut out_of_stock = 0_u64;
        // Quantities and reorder points belong to balances, not SKU masters.
        // Classify each SKU once after summing its locations, using decimals.
        let mut stmt = conn
            .prepare(
                "SELECT decimal_sum(ib.quantity_on_hand), decimal_max(ib.reorder_point)
             FROM inventory_items ii LEFT JOIN inventory_balances ib ON ib.item_id = ii.id
             GROUP BY ii.id",
            )
            .map_err(map_db_error)?;
        let rows = stmt
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?)))
            .map_err(map_db_error)?;
        for row in rows {
            let (quantity, reorder) = row.map_err(map_db_error)?;
            let quantity = parse_decimal_value(&quantity, "quantity_on_hand")?;
            let reorder = reorder
                .map(|value| parse_decimal_value(&value, "reorder_point"))
                .transpose()?
                .unwrap_or(Decimal::TEN);
            total_skus += 1;
            if quantity <= Decimal::ZERO {
                out_of_stock += 1;
            } else if quantity <= reorder {
                low_stock += 1;
            } else {
                in_stock += 1;
            }
        }

        // Total inventory value, accumulated exactly (quantity x unit cost on
        // TEXT money columns would drift through IEEE-754 with built-in SUM).
        let total_value: String = conn
            .query_row(
                r"
                SELECT decimal_sum_product(ib.quantity_on_hand, COALESCE(pv.cost, pv.price, 0))
                FROM inventory_items ii
                LEFT JOIN inventory_balances ib ON ii.id = ib.item_id
                LEFT JOIN product_variants pv ON ii.sku = pv.sku
                ",
                [],
                |row| row.get(0),
            )
            .map_err(map_db_error)?;

        let total_value = parse_decimal_value(&total_value, "total_value")?;

        Ok(InventoryHealth {
            total_skus,
            in_stock_skus: in_stock,
            low_stock_skus: low_stock,
            out_of_stock_skus: out_of_stock,
            total_value,
            turnover_ratio: None,
        })
    }

    fn get_low_stock_items(&self, threshold: Option<Decimal>) -> Result<Vec<LowStockItem>> {
        let conn = self.conn()?;
        let threshold = threshold.unwrap_or(Decimal::from(10));

        // inventory_balances stores `quantity_on_hand` and `quantity_allocated`
        // (per migration 002), and `reorder_point` lives on inventory_balances,
        // not inventory_items. Quantities are TEXT decimals, so they are
        // aggregated with the exact `decimal_sum` aggregate (see money_agg)
        // rather than SUM(CAST(.. AS REAL)); the availability arithmetic,
        // threshold filter, and sort happen on exact `Decimal`s in Rust.
        let mut stmt = conn
            .prepare(
                r"
                SELECT
                    ii.sku,
                    ii.name,
                    decimal_sum(ib.quantity_on_hand) as on_hand,
                    decimal_sum(ib.quantity_allocated) as allocated,
                    decimal_max(ib.reorder_point) as reorder_point
                FROM inventory_items ii
                LEFT JOIN inventory_balances ib ON ii.id = ib.item_id
                GROUP BY ii.id, ii.sku, ii.name
                ",
            )
            .map_err(map_db_error)?;

        let rows = stmt
            .query_map([], |row| {
                let sku: String = row.get(0)?;
                let name: String = row.get(1)?;
                let on_hand: String = row.get(2)?;
                let allocated: String = row.get(3)?;
                let reorder_point: Option<String> = row.get(4)?;
                Ok((sku, name, on_hand, allocated, reorder_point))
            })
            .map_err(map_db_error)?;

        let mut results = Vec::new();
        for row in rows {
            let (sku, name, on_hand, allocated, reorder_point) = row.map_err(map_db_error)?;
            let on_hand = parse_decimal_value(&on_hand, "on_hand")?;
            let allocated = parse_decimal_value(&allocated, "allocated")?;
            let available = on_hand - allocated;
            if available > threshold {
                continue;
            }
            let reorder_point =
                reorder_point.map(|s| parse_decimal_value(&s, "reorder_point")).transpose()?;
            results.push(LowStockItem {
                sku,
                name,
                on_hand,
                allocated,
                available,
                reorder_point,
                average_daily_sales: None,
                days_of_stock: None,
            });
        }
        results.sort_by(|a, b| a.available.cmp(&b.available));

        Ok(results)
    }

    fn get_inventory_movement(&self, query: AnalyticsQuery) -> Result<Vec<InventoryMovement>> {
        let conn = self.conn()?;
        let (start, end) = self.get_date_range(&query);
        let start_str = start.to_rfc3339();
        let end_str = end.to_rfc3339();

        let mut stmt = conn
            .prepare(
                r"
                SELECT
                    ii.sku,
                    ii.name,
                    COALESCE(SUM(CASE WHEN it.transaction_type = 'sale' THEN ABS(it.quantity) ELSE 0 END), 0) as sold,
                    COALESCE(SUM(CASE WHEN it.transaction_type = 'adjustment_in' THEN it.quantity ELSE 0 END), 0) as received,
                    COALESCE(SUM(CASE WHEN it.transaction_type = 'return' THEN it.quantity ELSE 0 END), 0) as returned,
                    COALESCE(SUM(CASE WHEN it.transaction_type IN ('adjustment_in', 'adjustment_out') THEN it.quantity ELSE 0 END), 0) as adjusted,
                    COALESCE(SUM(it.quantity), 0) as net_change
                FROM inventory_items ii
                LEFT JOIN inventory_transactions it ON ii.id = it.item_id
                    AND it.created_at >= ?1 AND it.created_at <= ?2
                GROUP BY ii.id
                HAVING net_change != 0
                ORDER BY ABS(net_change) DESC
                LIMIT 50
                ",
            )
            .map_err(map_db_error)?;

        let rows = stmt
            .query_map([&start_str, &end_str], |row| {
                let sku: String = row.get(0)?;
                let name: String = row.get(1)?;
                let sold: i64 = row.get(2)?;
                let received: i64 = row.get(3)?;
                let returned: i64 = row.get(4)?;
                let adjusted: i64 = row.get(5)?;
                let net_change: i64 = row.get(6)?;
                Ok((sku, name, sold, received, returned, adjusted, net_change))
            })
            .map_err(map_db_error)?;

        let mut results = Vec::new();
        for row in rows {
            let (sku, name, sold, received, returned, adjusted, net_change) =
                row.map_err(map_db_error)?;
            results.push(InventoryMovement {
                sku,
                name,
                units_sold: sold as u64,
                units_received: received as u64,
                units_returned: returned as u64,
                units_adjusted: adjusted,
                net_change,
            });
        }

        Ok(results)
    }

    fn get_order_status_breakdown(&self, query: AnalyticsQuery) -> Result<OrderStatusBreakdown> {
        let conn = self.conn()?;
        let (start, end) = self.get_date_range(&query);
        let start_str = start.to_rfc3339();
        let end_str = end.to_rfc3339();

        let mut stmt = conn
            .prepare(
                r"
                SELECT status, COUNT(*) as cnt
                FROM orders
                WHERE created_at >= ?1 AND created_at <= ?2
                GROUP BY status
                ",
            )
            .map_err(map_db_error)?;

        let rows = stmt
            .query_map([&start_str, &end_str], |row| {
                let status: String = row.get(0)?;
                let count: i64 = row.get(1)?;
                Ok((status, count))
            })
            .map_err(map_db_error)?;

        let mut breakdown = OrderStatusBreakdown::default();
        for row in rows {
            let (status, count) = row.map_err(map_db_error)?;
            let count = count as u64;
            breakdown.total += count;
            match status.as_str() {
                "pending" => breakdown.pending = count,
                "confirmed" => breakdown.confirmed = count,
                "processing" => breakdown.processing = count,
                "shipped" => breakdown.shipped = count,
                "delivered" => breakdown.delivered = count,
                "cancelled" => breakdown.cancelled = count,
                "refunded" => breakdown.refunded = count,
                _ => {}
            }
        }

        Ok(breakdown)
    }

    fn get_fulfillment_metrics(&self, query: AnalyticsQuery) -> Result<FulfillmentMetrics> {
        let conn = self.conn()?;
        let (start, end) = self.get_date_range(&query);
        let (start, end) = (start.to_rfc3339(), end.to_rfc3339());
        let period = [start.as_str(), end.as_str()];

        // Shipments handed to a carrier in the period: how long after the
        // order was placed. Whole seconds, as the Postgres backend counts them.
        let (shipped, seconds_to_ship): (i64, i64) = conn
            .query_row(
                r"
                SELECT COUNT(seconds), COALESCE(SUM(seconds), 0) FROM (
                    SELECT CAST(strftime('%s', s.shipped_at) AS INTEGER)
                         - CAST(strftime('%s', o.created_at) AS INTEGER) AS seconds
                    FROM shipments s
                    JOIN orders o ON o.id = s.order_id
                    WHERE s.shipped_at >= ?1 AND s.shipped_at <= ?2
                )
                ",
                period,
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(map_db_error)?;

        // Shipments delivered in the period: how long after they shipped.
        let (delivered, seconds_to_deliver): (i64, i64) = conn
            .query_row(
                r"
                SELECT COUNT(seconds), COALESCE(SUM(seconds), 0) FROM (
                    SELECT CAST(strftime('%s', delivered_at) AS INTEGER)
                         - CAST(strftime('%s', shipped_at) AS INTEGER) AS seconds
                    FROM shipments
                    WHERE delivered_at >= ?1 AND delivered_at <= ?2
                )
                ",
                period,
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(map_db_error)?;

        // Of those that carried a delivery estimate, how many met it.
        let (estimated, on_time): (i64, i64) = conn
            .query_row(
                r"
                SELECT COUNT(late), COALESCE(SUM(1 - late), 0) FROM (
                    SELECT CAST(strftime('%s', delivered_at) AS INTEGER)
                         > CAST(strftime('%s', estimated_delivery) AS INTEGER) AS late
                    FROM shipments
                    WHERE delivered_at >= ?1 AND delivered_at <= ?2
                )
                ",
                period,
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(map_db_error)?;

        // The two counts below describe the store as it stands, whatever
        // period was asked for.
        let today_start = Self::start_of_day(Utc::now().date_naive()).to_rfc3339();
        let shipped_today: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM orders WHERE status = 'shipped' AND updated_at >= ?1",
                [&today_start],
                |row| row.get(0),
            )
            .map_err(map_db_error)?;

        let awaiting_shipment: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM orders WHERE status IN ('confirmed', 'processing')",
                [],
                |row| row.get(0),
            )
            .map_err(map_db_error)?;

        Ok(FulfillmentMetrics {
            avg_time_to_ship_hours: analytics_rules::average_hours(seconds_to_ship, shipped),
            avg_time_to_deliver_hours: analytics_rules::average_hours(
                seconds_to_deliver,
                delivered,
            ),
            // Nothing records when an order was promised to ship.
            on_time_shipping_percent: None,
            on_time_delivery_percent: analytics_rules::share_percent(on_time, estimated),
            shipped_today: shipped_today as u64,
            awaiting_shipment: awaiting_shipment as u64,
        })
    }

    fn get_return_metrics(&self, query: AnalyticsQuery) -> Result<ReturnMetrics> {
        let conn = self.conn()?;
        let (start, end) = self.get_date_range(&query);
        let start_str = start.to_rfc3339();
        let end_str = end.to_rfc3339();

        // Total returns
        let total_returns: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM returns WHERE created_at >= ?1 AND created_at <= ?2",
                [&start_str, &end_str],
                |row| row.get(0),
            )
            .map_err(map_db_error)?;

        // Total orders for return rate
        let total_orders: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM orders WHERE created_at >= ?1 AND created_at <= ?2",
                [&start_str, &end_str],
                |row| row.get(0),
            )
            .map_err(map_db_error)?;

        let return_rate = if total_orders > 0 {
            Decimal::from(total_returns * 100) / Decimal::from(total_orders)
        } else {
            Decimal::ZERO
        };

        // Total refunded (exclude rejected and cancelled returns)
        let total_refunded: String = conn
            .query_row(
                r"
                SELECT decimal_sum(refund_amount)
                FROM returns
                WHERE created_at >= ?1 AND created_at <= ?2
                  AND status NOT IN ('rejected', 'cancelled')
                ",
                [&start_str, &end_str],
                |row| row.get(0),
            )
            .map_err(map_db_error)?;

        // Returns by reason
        let mut stmt = conn
            .prepare(
                r"
                SELECT reason, COUNT(*) as cnt
                FROM returns
                WHERE created_at >= ?1 AND created_at <= ?2
                GROUP BY reason
                ORDER BY cnt DESC
                ",
            )
            .map_err(map_db_error)?;

        let rows = stmt
            .query_map([&start_str, &end_str], |row| {
                let reason: String = row.get(0)?;
                let count: i64 = row.get(1)?;
                Ok((reason, count))
            })
            .map_err(map_db_error)?;

        let mut by_reason = Vec::new();
        for row in rows {
            let (reason, count) = row.map_err(map_db_error)?;
            let percentage = if total_returns > 0 {
                Decimal::from(count * 100) / Decimal::from(total_returns)
            } else {
                Decimal::ZERO
            };
            by_reason.push(ReturnReasonCount { reason, count: count as u64, percentage });
        }

        // Get top returned products (units_sold scoped to the same period and non-cancelled orders)
        let mut stmt = conn
            .prepare(
                r"
                SELECT
                    ri.sku,
                    MAX(ri.name) as name,
                    SUM(ri.quantity) as units_returned,
                    COALESCE(
                        (
                            SELECT SUM(oi.quantity)
                            FROM order_items oi
                            JOIN orders o ON oi.order_id = o.id
                            WHERE oi.sku = ri.sku
                              AND o.created_at >= ?1 AND o.created_at <= ?2
                              AND o.status NOT IN ('cancelled', 'refunded')
                        ),
                        0
                    ) as units_sold
                FROM return_items ri
                JOIN returns r ON ri.return_id = r.id
                WHERE r.created_at >= ?1 AND r.created_at <= ?2
                GROUP BY ri.sku
                ORDER BY units_returned DESC, ri.sku ASC
                LIMIT 10
                ",
            )
            .map_err(map_db_error)?;

        let product_rows = stmt
            .query_map([&start_str, &end_str], |row| {
                let sku: String = row.get(0)?;
                let name: String = row.get(1)?;
                let units_returned: i64 = row.get(2)?;
                let units_sold: i64 = row.get(3)?;
                Ok((sku, name, units_returned, units_sold))
            })
            .map_err(map_db_error)?;

        let mut top_returned_products = Vec::new();
        for row in product_rows {
            let (sku, name, units_returned, units_sold) = row.map_err(map_db_error)?;
            let return_rate = if units_sold > 0 {
                Decimal::from(units_returned * 100) / Decimal::from(units_sold)
            } else {
                Decimal::ZERO
            };
            top_returned_products.push(TopReturnedProduct {
                sku,
                name,
                units_returned: units_returned as u64,
                units_sold: units_sold as u64,
                return_rate_percent: return_rate,
            });
        }

        let total_refunded = parse_decimal_value(&total_refunded, "total_refunded")?;

        Ok(ReturnMetrics {
            total_returns: total_returns as u64,
            return_rate_percent: return_rate,
            total_refunded,
            by_reason,
            top_returned_products,
        })
    }

    fn get_demand_forecast(
        &self,
        skus: Option<Vec<String>>,
        days_ahead: u32,
    ) -> Result<Vec<DemandForecast>> {
        use rust_decimal::prelude::ToPrimitive;

        let conn = self.conn()?;
        let days_back: i64 = 30; // Use 30 days of history
        let start = (Utc::now() - Duration::days(days_back)).to_rfc3339();

        // Build SKU filter
        let mut params: Vec<Box<dyn ToSql>> = vec![Box::new(start)];
        let where_clause = match &skus {
            Some(sku_list) if !sku_list.is_empty() => {
                let placeholders = sku_list.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
                for sku in sku_list {
                    params.push(Box::new(sku.clone()));
                }
                format!("WHERE ii.sku IN ({placeholders})")
            }
            _ => String::new(),
        };

        // Aggregate balances and sales in separate subqueries so multi-location
        // SKUs never multiply demand via a Cartesian join, and keep exact
        // decimal quantities without coercing through f64.
        let query = format!(
            r"
            SELECT
                ii.sku,
                ii.name,
                COALESCE(s.total_sold, '0') as total_sold,
                COALESCE(b.total_on_hand, '0') as total_on_hand,
                COALESCE(b.total_allocated, '0') as total_allocated
            FROM inventory_items ii
            LEFT JOIN (
                SELECT
                    item_id,
                    decimal_sum(quantity_on_hand) as total_on_hand,
                    decimal_sum(quantity_allocated) as total_allocated
                FROM inventory_balances
                GROUP BY item_id
            ) b ON ii.id = b.item_id
            LEFT JOIN (
                SELECT
                    item_id,
                    decimal_sum(
                        CASE
                            WHEN SUBSTR(CAST(quantity AS TEXT), 1, 1) = '-'
                                THEN SUBSTR(CAST(quantity AS TEXT), 2)
                            ELSE CAST(quantity AS TEXT)
                        END
                    ) as total_sold
                FROM inventory_transactions
                WHERE transaction_type = 'sale' AND created_at >= ?
                GROUP BY item_id
            ) s ON ii.id = s.item_id
            {where_clause}
            "
        );

        let mut stmt = conn.prepare(&query).map_err(map_db_error)?;

        let params_refs: Vec<&dyn ToSql> = params.iter().map(std::convert::AsRef::as_ref).collect();
        let rows = stmt
            .query_map(params_refs.as_slice(), |row| {
                let sku: String = row.get(0)?;
                let name: String = row.get(1)?;
                let total_sold: String = row.get(2)?;
                let total_on_hand: String = row.get(3)?;
                let total_allocated: String = row.get(4)?;
                Ok((sku, name, total_sold, total_on_hand, total_allocated))
            })
            .map_err(map_db_error)?;

        let days_back_dec = Decimal::from(days_back);
        let low_stock_cutoff = Decimal::from(50);
        let rising_threshold = Decimal::ONE;
        let falling_threshold = Decimal::new(5, 1);

        let mut results = Vec::new();
        for row in rows {
            let (sku, name, total_sold, total_on_hand, total_allocated) =
                row.map_err(map_db_error)?;
            let total_sold_dec = parse_decimal_value(&total_sold, "total_sold")?;
            let on_hand_dec = parse_decimal_value(&total_on_hand, "total_on_hand")?;
            let allocated_dec = parse_decimal_value(&total_allocated, "total_allocated")?;
            let avg_daily_dec = total_sold_dec / days_back_dec;
            let current_stock_dec = on_hand_dec - allocated_dec;

            if !(avg_daily_dec > Decimal::ZERO || current_stock_dec < low_stock_cutoff) {
                continue;
            }

            let forecasted = avg_daily_dec * Decimal::from(days_ahead);
            let days_until_stockout = if avg_daily_dec > Decimal::ZERO {
                (current_stock_dec / avg_daily_dec).trunc().to_i32()
            } else {
                None
            };

            let trend = if avg_daily_dec > rising_threshold {
                Trend::Rising
            } else if avg_daily_dec < falling_threshold {
                Trend::Falling
            } else {
                Trend::Stable
            };

            results.push(DemandForecast {
                sku,
                name,
                average_daily_demand: avg_daily_dec,
                forecasted_demand: forecasted,
                confidence: Decimal::new(7, 1), // Simple confidence score: 0.7
                current_stock: current_stock_dec,
                days_until_stockout,
                recommended_reorder_qty: if days_until_stockout.is_some_and(|d| d < 14) {
                    Some(avg_daily_dec * Decimal::from(30)) // 30 days supply
                } else {
                    None
                },
                recommended_reorder_date: None,
                trend,
            });
        }

        results.sort_by(|a, b| {
            b.average_daily_demand.cmp(&a.average_daily_demand).then_with(|| a.sku.cmp(&b.sku))
        });
        results.truncate(50);

        Ok(results)
    }

    fn get_revenue_forecast(
        &self,
        periods_ahead: u32,
        granularity: TimeGranularity,
    ) -> Result<Vec<RevenueForecast>> {
        let conn = self.conn()?;

        // Get historical revenue by period
        let days_back = match granularity {
            TimeGranularity::Day => 90,
            TimeGranularity::Week => 180,
            TimeGranularity::Month => 365,
            _ => 365,
        };

        let start = (Utc::now() - Duration::days(days_back)).to_rfc3339();
        let group_expr = match granularity {
            TimeGranularity::Day => "strftime('%Y-%m-%d', created_at)".to_string(),
            TimeGranularity::Week => ISO_WEEK_EXPR.to_string(),
            TimeGranularity::Month => "strftime('%Y-%m', created_at)".to_string(),
            _ => "strftime('%Y-%m', created_at)".to_string(),
        };

        // Average revenue per period, computed with exact `Decimal` arithmetic.
        // Money is stored as TEXT, so SQL `SUM`/`AVG` would coerce it to f64 and
        // drift (e.g. 0.10 + 0.20 -> 0.30000000000000004); the `decimal_sum`
        // aggregate sums the TEXT money exactly, and we divide by the period count
        // in Rust — matching the Postgres backend's exact NUMERIC average.
        let (total_str, period_count): (String, i64) = conn
            .query_row(
                &format!(
                    r"
                    SELECT decimal_sum(period_revenue), COUNT(*) FROM (
                        SELECT decimal_sum(total_amount) as period_revenue
                        FROM orders
                        WHERE created_at >= ?1
                          AND status NOT IN ('cancelled', 'refunded')
                        GROUP BY {group_expr}
                    )
                    "
                ),
                [&start],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(map_db_error)?;

        let avg_revenue_dec = if period_count > 0 {
            parse_decimal_value(&total_str, "period_revenue")? / Decimal::from(period_count)
        } else {
            Decimal::ZERO
        };

        // Generate forecast periods
        let mut results = Vec::new();
        let variance = Decimal::new(15, 2); // 0.15 = 15% variance
        let one = Decimal::ONE;
        for i in 1..=periods_ahead {
            let period_label = format!("Period +{i}");
            let lower = avg_revenue_dec * (one - variance);
            let upper = avg_revenue_dec * (one + variance);

            results.push(RevenueForecast {
                period: period_label,
                forecasted_revenue: avg_revenue_dec,
                lower_bound: lower,
                upper_bound: upper,
                confidence_level: Decimal::new(8, 1), // 0.8
                based_on_periods: (days_back / 30) as u32,
            });
        }

        Ok(results)
    }

    fn get_sales_summary_batch(&self, queries: Vec<AnalyticsQuery>) -> Result<Vec<SalesSummary>> {
        validate_batch_size(&queries)?;
        let mut results = Vec::with_capacity(queries.len());
        for query in queries {
            results.push(self.get_sales_summary(query)?);
        }
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SqliteDatabase;
    use rust_decimal_macros::dec;
    use stateset_core::{AnalyticsQuery, AnalyticsRepository, TimePeriod};

    fn fresh_repo() -> SqliteAnalyticsRepository {
        SqliteDatabase::in_memory().expect("in-memory").analytics()
    }

    fn last_30_days() -> AnalyticsQuery {
        AnalyticsQuery::new().period(TimePeriod::Last30Days)
    }

    #[test]
    fn iso_week_expr_matches_postgres_iso_labels() {
        // The production `ISO_WEEK_EXPR` references the `created_at` column; wrap
        // the bound date in a subquery aliasing it so the EXACT expression used by
        // get_revenue_by_period is exercised. Expected labels are the ISO-8601
        // week (matching Postgres `to_char(..., 'IYYY-"W"IW')`) for year-boundary
        // dates, where the old `%W` calendar-week label diverged.
        let db = SqliteDatabase::in_memory().expect("in-memory");
        let conn = db.pool().get().expect("conn");
        let sql = format!("SELECT {ISO_WEEK_EXPR} FROM (SELECT ?1 AS created_at)");
        for (date, expected) in [
            ("2023-01-01", "2022-W52"), // Sunday → ISO week 52 of 2022
            ("2023-01-02", "2023-W01"), // Monday → ISO week 1 of 2023
            ("2023-12-31", "2023-W52"), // Sunday → ISO week 52 of 2023
            ("2024-12-30", "2025-W01"), // Monday → ISO week 1 of 2025
        ] {
            let got: String = conn.query_row(&sql, [date], |row| row.get(0)).expect("query");
            assert_eq!(got, expected, "ISO week label for {date}");
        }
    }

    #[test]
    fn empty_db_sales_summary_is_zero() {
        let repo = fresh_repo();
        let summary = repo.get_sales_summary(last_30_days()).expect("ok");
        assert_eq!(summary.total_revenue, dec!(0));
        assert_eq!(summary.order_count, 0);
    }

    /// Seed one customer with the given order totals (all created "now",
    /// so they fall inside every period the tests query).
    fn seed_customer_orders(repo: &SqliteAnalyticsRepository, customer_id: &str, totals: &[&str]) {
        let conn = repo.conn().expect("conn");
        conn.execute(
            "INSERT INTO customers (id, email, first_name, last_name) VALUES (?1, ?2, 'A', 'B')",
            rusqlite::params![customer_id, format!("{customer_id}@example.com")],
        )
        .expect("insert customer");
        let now = Utc::now().to_rfc3339();
        for (i, total) in totals.iter().enumerate() {
            conn.execute(
                "INSERT INTO orders (id, order_number, customer_id, status, total_amount, created_at)
                 VALUES (?1, ?2, ?3, 'completed', ?4, ?5)",
                rusqlite::params![
                    format!("{customer_id}-o{i}"),
                    format!("{customer_id}-N{i}"),
                    customer_id,
                    total,
                    now
                ],
            )
            .expect("insert order");
        }
    }

    #[test]
    fn decimal_average_is_exact_and_zero_safe() {
        assert_eq!(decimal_average(dec!(0.60), 3), dec!(0.20));
        assert_eq!(decimal_average(dec!(10), 4), dec!(2.5));
        assert_eq!(decimal_average(dec!(10), 0), Decimal::ZERO);
        assert_eq!(decimal_average(dec!(10), -1), Decimal::ZERO);
    }

    #[test]
    fn sales_summary_average_order_value_uses_exact_decimal_math() {
        let repo = fresh_repo();
        // 0.10 + 0.20 + 0.30 drifts under IEEE-754 SUM (0.6000000000000001).
        seed_customer_orders(&repo, "c1", &["0.10", "0.20"]);
        seed_customer_orders(&repo, "c2", &["0.30"]);

        let summary = repo.get_sales_summary(last_30_days()).expect("summary");
        assert_eq!(summary.total_revenue, dec!(0.60));
        assert_eq!(summary.order_count, 3);
        assert_eq!(summary.average_order_value, dec!(0.20));
        assert_eq!(summary.average_order_value.to_string(), "0.20");
    }

    #[test]
    fn customer_metrics_lifetime_value_uses_exact_decimal_math() {
        let repo = fresh_repo();
        seed_customer_orders(&repo, "c1", &["0.10", "0.20"]);
        seed_customer_orders(&repo, "c2", &["0.30"]);

        let metrics = repo.get_customer_metrics(last_30_days()).expect("metrics");
        // (0.30 + 0.30) / 2 purchasing customers.
        assert_eq!(metrics.average_lifetime_value, dec!(0.30));
        assert_eq!(metrics.returning_customers, 1);
    }

    #[test]
    fn top_customers_average_order_value_uses_exact_decimal_math() {
        let repo = fresh_repo();
        seed_customer_orders(&repo, "c1", &["0.10", "0.20"]);

        let top = repo.get_top_customers(last_30_days()).expect("top customers");
        assert_eq!(top.len(), 1);
        assert_eq!(top[0].total_spent, dec!(0.30));
        assert_eq!(top[0].order_count, 2);
        assert_eq!(top[0].average_order_value, dec!(0.15));
    }

    #[test]
    fn empty_db_revenue_by_period_is_empty_or_zero() {
        let repo = fresh_repo();
        let rows = repo.get_revenue_by_period(last_30_days()).expect("ok");
        // Empty or all-zero rows are both acceptable when no orders exist.
        assert!(rows.iter().all(|r| r.revenue == dec!(0) && r.order_count == 0));
    }

    #[test]
    fn empty_db_top_products_is_empty() {
        let repo = fresh_repo();
        let rows = repo.get_top_products(last_30_days()).expect("ok");
        assert!(rows.is_empty());
    }

    #[test]
    fn empty_db_product_performance_is_empty() {
        let repo = fresh_repo();
        let rows = repo.get_product_performance(last_30_days()).expect("ok");
        assert!(rows.is_empty());
    }

    #[test]
    fn empty_db_customer_metrics_zero() {
        let repo = fresh_repo();
        let m = repo.get_customer_metrics(last_30_days()).expect("ok");
        assert_eq!(m.total_customers, 0);
        assert_eq!(m.new_customers, 0);
    }

    #[test]
    fn empty_db_top_customers_is_empty() {
        let repo = fresh_repo();
        let rows = repo.get_top_customers(last_30_days()).expect("ok");
        assert!(rows.is_empty());
    }

    #[test]
    fn empty_db_inventory_health_zero() {
        let repo = fresh_repo();
        let h = repo.get_inventory_health().expect("ok");
        assert_eq!(h.total_skus, 0);
        assert_eq!(h.total_value, dec!(0));
    }

    #[test]
    fn empty_db_low_stock_items_is_empty() {
        let repo = fresh_repo();
        let rows = repo.get_low_stock_items(Some(dec!(10))).expect("ok");
        assert!(rows.is_empty());
    }

    /// Seed an inventory item with one balance row per quantity (each in its
    /// own location, since balances are unique per (item, location)).
    fn seed_item_with_balances(repo: &SqliteAnalyticsRepository, sku: &str, quantities: &[&str]) {
        let conn = repo.conn().expect("conn");
        conn.execute(
            "INSERT INTO inventory_items (sku, name) VALUES (?1, ?2)",
            rusqlite::params![sku, format!("Item {sku}")],
        )
        .expect("insert item");
        let item_id = conn.last_insert_rowid();
        for (i, qty) in quantities.iter().enumerate() {
            let location_id = (i + 1) as i64;
            conn.execute(
                "INSERT OR IGNORE INTO inventory_locations (id, name, code) VALUES (?1, ?2, ?3)",
                rusqlite::params![
                    location_id,
                    format!("Loc {location_id}"),
                    format!("LOC-{location_id}")
                ],
            )
            .expect("insert location");
            conn.execute(
                // quantity_available must satisfy the balance identity
                // (migration 092), so seed it alongside on_hand.
                "INSERT INTO inventory_balances (item_id, location_id, quantity_on_hand, quantity_available)
                 VALUES (?1, ?2, ?3, ?3)",
                rusqlite::params![item_id, location_id, qty],
            )
            .expect("insert balance");
        }
    }

    #[test]
    fn low_stock_items_sum_quantities_exactly() {
        let repo = fresh_repo();
        // 0.1 + 0.2 sums to exactly 0.3; a float SUM yields 0.30000000000000004
        // and would wrongly drop the item at threshold 0.3.
        seed_item_with_balances(&repo, "LOW-A", &["0.1", "0.2"]);

        let rows = repo.get_low_stock_items(Some(dec!(0.3))).expect("ok");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].sku, "LOW-A");
        assert_eq!(rows[0].on_hand, dec!(0.3));
        assert_eq!(rows[0].available, dec!(0.3));
    }

    #[test]
    fn low_stock_threshold_comparison_is_exact_not_float() {
        let repo = fresh_repo();
        // Over the threshold by 1e-18: as f64 this rounds to exactly 10.0 and
        // a float comparison would wrongly include it.
        seed_item_with_balances(&repo, "LOW-B", &["10.000000000000000001"]);

        let rows = repo.get_low_stock_items(Some(dec!(10))).expect("ok");
        assert!(rows.iter().all(|r| r.sku != "LOW-B"), "10.000000000000000001 > 10 exactly");
    }

    #[test]
    fn low_stock_items_sort_numerically_not_lexicographically() {
        let repo = fresh_repo();
        seed_item_with_balances(&repo, "LOW-TEN", &["10"]);
        seed_item_with_balances(&repo, "LOW-TWO", &["2"]);

        let rows = repo.get_low_stock_items(Some(dec!(100))).expect("ok");
        let skus: Vec<&str> = rows.iter().map(|r| r.sku.as_str()).collect();
        assert_eq!(skus, vec!["LOW-TWO", "LOW-TEN"], "2 sorts before 10 numerically");
    }

    #[test]
    fn empty_db_inventory_movement_is_empty() {
        let repo = fresh_repo();
        let rows = repo.get_inventory_movement(last_30_days()).expect("ok");
        assert!(rows.is_empty());
    }

    #[test]
    fn empty_db_order_status_breakdown_returns_zero_counts() {
        let repo = fresh_repo();
        let b = repo.get_order_status_breakdown(last_30_days()).expect("ok");
        assert_eq!(b.pending, 0);
        assert_eq!(b.shipped, 0);
        assert_eq!(b.delivered, 0);
    }

    #[test]
    fn empty_db_fulfillment_metrics_zero_workload() {
        let repo = fresh_repo();
        let m = repo.get_fulfillment_metrics(last_30_days()).expect("ok");
        assert_eq!(m.shipped_today, 0);
        assert_eq!(m.awaiting_shipment, 0);
    }

    #[test]
    fn empty_db_return_metrics_zero() {
        let repo = fresh_repo();
        let m = repo.get_return_metrics(last_30_days()).expect("ok");
        assert_eq!(m.total_returns, 0);
    }

    #[test]
    fn batch_query_returns_one_summary_per_input() {
        let repo = fresh_repo();
        let queries = vec![last_30_days(), last_30_days(), last_30_days()];
        let summaries = repo.get_sales_summary_batch(queries).expect("ok");
        assert_eq!(summaries.len(), 3);
        assert!(summaries.iter().all(|s| s.total_revenue == dec!(0)));
    }
}
