//! PostgreSQL analytics repository implementation
//!
//! Read-only analytics queries against existing commerce tables.

use super::map_db_error;
use crate::rules::analytics as analytics_rules;
use chrono::{DateTime, Duration, NaiveDate, NaiveTime, Utc};
use rust_decimal::Decimal;
use sqlx::postgres::PgPool;
use stateset_core::{
    AnalyticsQuery, AnalyticsRepository, CustomerMetrics, DemandForecast, FulfillmentMetrics,
    InventoryHealth, InventoryMovement, LowStockItem, OrderStatusBreakdown, ProductId,
    ProductPerformance, Result, ReturnMetrics, ReturnReasonCount, RevenueByPeriod, RevenueForecast,
    SalesSummary, TimeGranularity, TopCustomer, TopProduct, TopReturnedProduct, Trend,
    validate_batch_size,
};
use uuid::Uuid;

/// PostgreSQL analytics repository
#[derive(Debug, Clone)]
pub struct PgAnalyticsRepository {
    pool: PgPool,
}

impl PgAnalyticsRepository {
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    const fn start_of_day(date: NaiveDate) -> DateTime<Utc> {
        DateTime::from_naive_utc_and_offset(date.and_time(NaiveTime::MIN), Utc)
    }

    /// The instants `query` covers, both ends included. See
    /// [`analytics_rules::period_range`].
    fn get_date_range(&self, query: &AnalyticsQuery) -> (DateTime<Utc>, DateTime<Utc>) {
        analytics_rules::period_range(query, Utc::now())
    }

    // Async implementations
    pub async fn get_sales_summary_async(&self, query: AnalyticsQuery) -> Result<SalesSummary> {
        let (start, end) = self.get_date_range(&query);

        let row: (Decimal, i64, Decimal, i64) = sqlx::query_as(
            r#"
            SELECT
                COALESCE(SUM(total_amount), 0) as revenue,
                COUNT(*) as order_count,
                COALESCE(SUM(total_amount) / NULLIF(COUNT(*), 0), 0) as avg_order,
                COUNT(DISTINCT customer_id) as unique_customers
            FROM orders
            WHERE created_at >= $1 AND created_at <= $2
              AND status NOT IN ('cancelled', 'refunded')
            "#,
        )
        .bind(start)
        .bind(end)
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        let (revenue, order_count, avg_order, unique_customers) = row;

        let items_sold: i64 = sqlx::query_scalar(
            r#"
            SELECT COALESCE(SUM(oi.quantity), 0)
            FROM order_items oi
            JOIN orders o ON oi.order_id = o.id
            WHERE o.created_at >= $1 AND o.created_at <= $2
              AND o.status NOT IN ('cancelled', 'refunded')
            "#,
        )
        .bind(start)
        .bind(end)
        .fetch_one(&self.pool)
        .await
        .unwrap_or(0);

        // The same length of time, ending where this period starts. Skipped
        // only when the caller says not to compare.
        let (revenue_change_percent, order_count_change_percent) =
            if query.compare_previous == Some(false) {
                (None, None)
            } else {
                let prev_end = start;
                let prev_start = prev_end - (end - start);
                let (prev_revenue, prev_order_count): (Decimal, i64) = sqlx::query_as(
                    r#"
                    SELECT
                        COALESCE(SUM(total_amount), 0) as revenue,
                        COUNT(*) as order_count
                    FROM orders
                    WHERE created_at >= $1 AND created_at < $2
                      AND status NOT IN ('cancelled', 'refunded')
                    "#,
                )
                .bind(prev_start)
                .bind(prev_end)
                .fetch_one(&self.pool)
                .await
                .map_err(map_db_error)?;
                (
                    analytics_rules::change_percent(revenue, prev_revenue),
                    analytics_rules::change_percent(
                        Decimal::from(order_count),
                        Decimal::from(prev_order_count),
                    ),
                )
            };

        Ok(SalesSummary {
            total_revenue: revenue,
            order_count: order_count as u64,
            average_order_value: avg_order,
            items_sold: items_sold as u64,
            unique_customers: unique_customers as u64,
            revenue_change_percent,
            order_count_change_percent,
            period_start: Some(start),
            period_end: Some(end),
        })
    }

    pub async fn get_revenue_by_period_async(
        &self,
        query: AnalyticsQuery,
    ) -> Result<Vec<RevenueByPeriod>> {
        let (start, end) = self.get_date_range(&query);
        let granularity = query.granularity.unwrap_or(TimeGranularity::Day);

        let date_format = match granularity {
            TimeGranularity::Hour => "YYYY-MM-DD HH24:00",
            TimeGranularity::Day => "YYYY-MM-DD",
            TimeGranularity::Week => "IYYY-\"W\"IW",
            TimeGranularity::Month => "YYYY-MM",
            TimeGranularity::Quarter => "YYYY-\"Q\"Q",
            TimeGranularity::Year => "YYYY",
            _ => "YYYY-MM-DD",
        };

        let sql = format!(
            r#"
            SELECT
                to_char(created_at, '{}') as period,
                COALESCE(SUM(total_amount), 0) as revenue,
                COUNT(*) as order_count,
                MIN(created_at) as period_start
            FROM orders
            WHERE created_at >= $1 AND created_at <= $2
              AND status NOT IN ('cancelled', 'refunded')
            GROUP BY to_char(created_at, '{}')
            ORDER BY period
            "#,
            date_format, date_format
        );

        let rows: Vec<(String, Decimal, i64, DateTime<Utc>)> = sqlx::query_as(&sql)
            .bind(start)
            .bind(end)
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        Ok(rows
            .into_iter()
            .map(|(period, revenue, order_count, period_start)| RevenueByPeriod {
                period,
                revenue,
                order_count: order_count as u64,
                period_start,
            })
            .collect())
    }

    pub async fn get_top_products_async(&self, query: AnalyticsQuery) -> Result<Vec<TopProduct>> {
        let (start, end) = self.get_date_range(&query);
        let limit = i64::from(query.limit.unwrap_or(10).min(super::MAX_LIST_LIMIT));

        type TopProductRow = (Option<Uuid>, String, String, i64, Decimal, i64, Decimal);
        let rows: Vec<TopProductRow> = sqlx::query_as(
            r#"
            SELECT
                MAX(oi.product_id::text)::uuid as product_id,
                oi.sku,
                MAX(oi.name) as name,
                SUM(oi.quantity)::bigint as units_sold,
                SUM(oi.total) as revenue,
                COUNT(DISTINCT oi.order_id)::bigint as order_count,
                AVG(oi.unit_price) as avg_price
            FROM order_items oi
            JOIN orders o ON oi.order_id = o.id
            WHERE o.created_at >= $1 AND o.created_at <= $2
              AND o.status NOT IN ('cancelled', 'refunded')
            GROUP BY oi.sku
            ORDER BY revenue DESC, oi.sku ASC
            LIMIT $3
            "#,
        )
        .bind(start)
        .bind(end)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        Ok(rows
            .into_iter()
            .map(|(product_id, sku, name, units_sold, revenue, order_count, avg_price)| {
                TopProduct {
                    product_id: product_id.map(ProductId::from_uuid),
                    sku,
                    name,
                    units_sold: units_sold as u64,
                    revenue,
                    order_count: order_count as u64,
                    average_price: avg_price,
                }
            })
            .collect())
    }

    pub async fn get_product_performance_async(
        &self,
        query: AnalyticsQuery,
    ) -> Result<Vec<ProductPerformance>> {
        let (start, end) = self.get_date_range(&query);
        let prev_end = start;
        let prev_start = prev_end - (end - start);

        let top_products = self.get_top_products_async(query).await?;
        if top_products.is_empty() {
            return Ok(Vec::new());
        }

        let prev_rows: Vec<(String, i64, Decimal)> = sqlx::query_as(
            r#"
            SELECT
                oi.sku,
                SUM(oi.quantity)::bigint as units_sold,
                SUM(oi.total) as revenue
            FROM order_items oi
            JOIN orders o ON oi.order_id = o.id
            WHERE o.created_at >= $1 AND o.created_at < $2
              AND o.status NOT IN ('cancelled', 'refunded')
            GROUP BY oi.sku
            "#,
        )
        .bind(prev_start)
        .bind(prev_end)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        let prev_by_sku: std::collections::HashMap<String, (u64, Decimal)> = prev_rows
            .into_iter()
            .map(|(sku, units, rev)| (sku, (units.max(0) as u64, rev)))
            .collect();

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

    pub async fn get_customer_metrics_async(
        &self,
        query: AnalyticsQuery,
    ) -> Result<CustomerMetrics> {
        let (start, end) = self.get_date_range(&query);

        let total_customers: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM customers")
            .fetch_one(&self.pool)
            .await
            .map_err(map_db_error)?;

        let new_customers: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM customers WHERE created_at >= $1 AND created_at <= $2",
        )
        .bind(start)
        .bind(end)
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        let returning_customers: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(*) FROM (
                SELECT customer_id FROM orders
                WHERE status NOT IN ('cancelled', 'refunded')
                GROUP BY customer_id
                HAVING COUNT(*) > 1
            ) t
            "#,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        let avg_ltv: Decimal = sqlx::query_scalar(
            r#"
            SELECT COALESCE(AVG(total), 0) FROM (
                SELECT customer_id, SUM(total_amount) as total
                FROM orders
                WHERE status NOT IN ('cancelled', 'refunded')
                GROUP BY customer_id
            ) t
            "#,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        let avg_orders: Decimal = sqlx::query_scalar(
            r#"
            SELECT COALESCE(AVG(cnt), 0) FROM (
                SELECT customer_id, COUNT(*)::numeric as cnt
                FROM orders
                WHERE status NOT IN ('cancelled', 'refunded')
                GROUP BY customer_id
            ) t
            "#,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        Ok(CustomerMetrics {
            total_customers: total_customers as u64,
            new_customers: new_customers as u64,
            returning_customers: returning_customers as u64,
            average_lifetime_value: avg_ltv,
            average_orders_per_customer: avg_orders,
            retention_rate_percent: None,
        })
    }

    pub async fn get_top_customers_async(&self, query: AnalyticsQuery) -> Result<Vec<TopCustomer>> {
        let (start, end) = self.get_date_range(&query);
        let limit = i64::from(query.limit.unwrap_or(10).min(super::MAX_LIST_LIMIT));

        type TopCustomerRow = (
            Uuid,
            String,
            String,
            Decimal,
            i64,
            Decimal,
            Option<DateTime<Utc>>,
            Option<DateTime<Utc>>,
        );
        let rows: Vec<TopCustomerRow> = sqlx::query_as(
            r#"
            SELECT
                c.id,
                c.email,
                COALESCE(c.first_name || ' ' || c.last_name, c.email) as name,
                COALESCE(SUM(o.total_amount), 0) as total_spent,
                COUNT(o.id)::bigint as order_count,
                COALESCE(AVG(o.total_amount), 0) as avg_order,
                MIN(o.created_at) as first_order,
                MAX(o.created_at) as last_order
            FROM customers c
            LEFT JOIN orders o ON c.id = o.customer_id
                AND o.status NOT IN ('cancelled', 'refunded')
                AND o.created_at >= $1 AND o.created_at <= $2
            GROUP BY c.id, c.email, c.first_name, c.last_name
            ORDER BY total_spent DESC, c.id ASC
            LIMIT $3
            "#,
        )
        .bind(start)
        .bind(end)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        Ok(rows
            .into_iter()
            .map(
                |(
                    customer_id,
                    email,
                    name,
                    total_spent,
                    order_count,
                    avg_order,
                    first_order,
                    last_order,
                )| TopCustomer {
                    customer_id,
                    email,
                    name,
                    total_spent,
                    order_count: order_count as u64,
                    average_order_value: avg_order,
                    first_order_date: first_order,
                    last_order_date: last_order,
                },
            )
            .collect())
    }

    pub async fn get_inventory_health_async(&self) -> Result<InventoryHealth> {
        let total_skus: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM inventory_items")
            .fetch_one(&self.pool)
            .await
            .map_err(map_db_error)?;

        let (in_stock, low_stock, out_of_stock): (i64, i64, i64) = sqlx::query_as(
            r#"
            SELECT
                COALESCE(SUM(CASE WHEN stock.on_hand > COALESCE(stock.reorder_point, 10) THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN stock.on_hand <= COALESCE(stock.reorder_point, 10) AND stock.on_hand > 0 THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN stock.on_hand <= 0 THEN 1 ELSE 0 END), 0)
            FROM (SELECT ii.id, COALESCE(SUM(ib.quantity_on_hand), 0) AS on_hand,
                         MAX(ib.reorder_point) AS reorder_point
                  FROM inventory_items ii LEFT JOIN inventory_balances ib ON ii.id = ib.item_id
                  GROUP BY ii.id) stock
            "#,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        let total_value: Decimal = sqlx::query_scalar(
            r#"
            SELECT COALESCE(SUM(ib.quantity_on_hand * COALESCE(pv.cost, pv.price, 0)), 0)
            FROM inventory_items ii
            LEFT JOIN inventory_balances ib ON ii.id = ib.item_id
            LEFT JOIN product_variants pv ON ii.sku = pv.sku
            "#,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        Ok(InventoryHealth {
            total_skus: total_skus as u64,
            in_stock_skus: in_stock as u64,
            low_stock_skus: low_stock as u64,
            out_of_stock_skus: out_of_stock as u64,
            total_value,
            turnover_ratio: None,
        })
    }

    pub async fn get_low_stock_items_async(
        &self,
        threshold: Option<Decimal>,
    ) -> Result<Vec<LowStockItem>> {
        let threshold_val = threshold.unwrap_or(Decimal::from(10));

        let rows: Vec<(String, String, Decimal, Decimal, Decimal, Option<Decimal>)> =
            sqlx::query_as(
                r#"
                SELECT
                    ii.sku,
                    ii.name,
                    COALESCE(SUM(ib.quantity_on_hand), 0) as on_hand,
                    COALESCE(SUM(ib.quantity_allocated), 0) as allocated,
                    COALESCE(SUM(ib.quantity_on_hand - ib.quantity_allocated), 0) as available,
                    MAX(ib.reorder_point)
                FROM inventory_items ii
                LEFT JOIN inventory_balances ib ON ii.id = ib.item_id
                GROUP BY ii.id, ii.sku, ii.name
                HAVING COALESCE(SUM(ib.quantity_on_hand - ib.quantity_allocated), 0) <= $1
                ORDER BY available ASC
                "#,
            )
            .bind(threshold_val)
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        Ok(rows
            .into_iter()
            .map(|(sku, name, on_hand, allocated, available, reorder_point)| LowStockItem {
                sku,
                name,
                on_hand,
                allocated,
                available,
                reorder_point,
                average_daily_sales: None,
                days_of_stock: None,
            })
            .collect())
    }

    pub async fn get_inventory_movement_async(
        &self,
        query: AnalyticsQuery,
    ) -> Result<Vec<InventoryMovement>> {
        let (start, end) = self.get_date_range(&query);

        let rows: Vec<(String, String, i64, i64, i64, i64, i64)> = sqlx::query_as(
            r#"
            SELECT
                ii.sku,
                ii.name,
                COALESCE(SUM(CASE WHEN it.transaction_type = 'sale' THEN ABS(it.quantity)::bigint ELSE 0 END), 0) as sold,
                COALESCE(SUM(CASE WHEN it.transaction_type = 'adjustment_in' THEN it.quantity::bigint ELSE 0 END), 0) as received,
                COALESCE(SUM(CASE WHEN it.transaction_type = 'return' THEN it.quantity::bigint ELSE 0 END), 0) as returned,
                COALESCE(SUM(CASE WHEN it.transaction_type IN ('adjustment_in', 'adjustment_out') THEN it.quantity::bigint ELSE 0 END), 0) as adjusted,
                COALESCE(SUM(it.quantity)::bigint, 0) as net_change
            FROM inventory_items ii
            LEFT JOIN inventory_transactions it ON ii.id = it.item_id
                AND it.created_at >= $1 AND it.created_at <= $2
            GROUP BY ii.id, ii.sku, ii.name
            HAVING COALESCE(SUM(it.quantity), 0) != 0
            ORDER BY ABS(COALESCE(SUM(it.quantity), 0)) DESC
            LIMIT 50
            "#,
        )
        .bind(start)
        .bind(end)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        Ok(rows
            .into_iter()
            .map(|(sku, name, sold, received, returned, adjusted, net_change)| InventoryMovement {
                sku,
                name,
                units_sold: sold as u64,
                units_received: received as u64,
                units_returned: returned as u64,
                units_adjusted: adjusted,
                net_change,
            })
            .collect())
    }

    pub async fn get_order_status_breakdown_async(
        &self,
        query: AnalyticsQuery,
    ) -> Result<OrderStatusBreakdown> {
        let (start, end) = self.get_date_range(&query);

        let rows: Vec<(String, i64)> = sqlx::query_as(
            r#"
            SELECT status, COUNT(*)::bigint as cnt
            FROM orders
            WHERE created_at >= $1 AND created_at <= $2
            GROUP BY status
            "#,
        )
        .bind(start)
        .bind(end)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        let mut breakdown = OrderStatusBreakdown::default();
        for (status, count) in rows {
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

    pub async fn get_fulfillment_metrics_async(
        &self,
        query: AnalyticsQuery,
    ) -> Result<FulfillmentMetrics> {
        let (start, end) = self.get_date_range(&query);

        // Shipments handed to a carrier in the period: how long after the
        // order was placed. Whole seconds, as the SQLite backend counts them.
        let (shipped, seconds_to_ship): (i64, i64) = sqlx::query_as(
            r#"
            SELECT COUNT(*),
                   COALESCE(SUM(FLOOR(EXTRACT(EPOCH FROM s.shipped_at))::bigint
                              - FLOOR(EXTRACT(EPOCH FROM o.created_at))::bigint), 0)::bigint
            FROM shipments s
            JOIN orders o ON o.id = s.order_id
            WHERE s.shipped_at >= $1 AND s.shipped_at <= $2
            "#,
        )
        .bind(start)
        .bind(end)
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        // Shipments delivered in the period: how long after they shipped.
        let (delivered, seconds_to_deliver): (i64, i64) = sqlx::query_as(
            r#"
            SELECT COUNT(*),
                   COALESCE(SUM(FLOOR(EXTRACT(EPOCH FROM delivered_at))::bigint
                              - FLOOR(EXTRACT(EPOCH FROM shipped_at))::bigint), 0)::bigint
            FROM shipments
            WHERE delivered_at >= $1 AND delivered_at <= $2
              AND shipped_at IS NOT NULL
            "#,
        )
        .bind(start)
        .bind(end)
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        // Of those that carried a delivery estimate, how many met it.
        let (estimated, on_time): (i64, i64) = sqlx::query_as(
            r#"
            SELECT COUNT(*),
                   COUNT(*) FILTER (
                       WHERE FLOOR(EXTRACT(EPOCH FROM delivered_at))
                          <= FLOOR(EXTRACT(EPOCH FROM estimated_delivery)))
            FROM shipments
            WHERE delivered_at >= $1 AND delivered_at <= $2
              AND estimated_delivery IS NOT NULL
            "#,
        )
        .bind(start)
        .bind(end)
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        // The two counts below describe the store as it stands, whatever
        // period was asked for.
        let today_start = Self::start_of_day(Utc::now().date_naive());
        let shipped_today: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM orders WHERE status = 'shipped' AND updated_at >= $1",
        )
        .bind(today_start)
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        let awaiting_shipment: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM orders WHERE status IN ('confirmed', 'processing')",
        )
        .fetch_one(&self.pool)
        .await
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

    pub async fn get_return_metrics_async(&self, query: AnalyticsQuery) -> Result<ReturnMetrics> {
        let (start, end) = self.get_date_range(&query);

        let total_returns: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM returns WHERE created_at >= $1 AND created_at <= $2",
        )
        .bind(start)
        .bind(end)
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        let total_orders: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM orders WHERE created_at >= $1 AND created_at <= $2",
        )
        .bind(start)
        .bind(end)
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        let return_rate = if total_orders > 0 {
            Decimal::from(total_returns * 100) / Decimal::from(total_orders)
        } else {
            Decimal::ZERO
        };

        let total_refunded: Decimal = sqlx::query_scalar(
            r#"
            SELECT COALESCE(SUM(refund_amount), 0)
            FROM returns
            WHERE created_at >= $1 AND created_at <= $2
              AND status NOT IN ('rejected', 'cancelled')
            "#,
        )
        .bind(start)
        .bind(end)
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        let reason_rows: Vec<(String, i64)> = sqlx::query_as(
            r#"
            SELECT reason, COUNT(*)::bigint as cnt
            FROM returns
            WHERE created_at >= $1 AND created_at <= $2
            GROUP BY reason
            ORDER BY cnt DESC
            "#,
        )
        .bind(start)
        .bind(end)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        let by_reason: Vec<ReturnReasonCount> = reason_rows
            .into_iter()
            .map(|(reason, count)| {
                let percentage = if total_returns > 0 {
                    Decimal::from(count * 100) / Decimal::from(total_returns)
                } else {
                    Decimal::ZERO
                };
                ReturnReasonCount { reason, count: count as u64, percentage }
            })
            .collect();

        // Get top returned products (units_sold scoped to the same period and non-cancelled orders)
        let product_rows: Vec<(String, String, i64, i64)> = sqlx::query_as(
            r#"
            SELECT
                ri.sku,
                MAX(ri.name) as name,
                SUM(ri.quantity)::bigint as units_returned,
                COALESCE(
                    (
                        SELECT SUM(oi.quantity)::bigint
                        FROM order_items oi
                        JOIN orders o ON oi.order_id = o.id
                        WHERE oi.sku = ri.sku
                          AND o.created_at >= $1 AND o.created_at <= $2
                          AND o.status NOT IN ('cancelled', 'refunded')
                    ),
                    0
                ) as units_sold
            FROM return_items ri
            JOIN returns r ON ri.return_id = r.id
            WHERE r.created_at >= $1 AND r.created_at <= $2
            GROUP BY ri.sku
            ORDER BY units_returned DESC, ri.sku ASC
            LIMIT 10
            "#,
        )
        .bind(start)
        .bind(end)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        let top_returned_products: Vec<TopReturnedProduct> = product_rows
            .into_iter()
            .map(|(sku, name, units_returned, units_sold)| {
                let return_rate = if units_sold > 0 {
                    Decimal::from(units_returned * 100) / Decimal::from(units_sold)
                } else {
                    Decimal::ZERO
                };
                TopReturnedProduct {
                    sku,
                    name,
                    units_returned: units_returned as u64,
                    units_sold: units_sold as u64,
                    return_rate_percent: return_rate,
                }
            })
            .collect();

        Ok(ReturnMetrics {
            total_returns: total_returns as u64,
            return_rate_percent: return_rate,
            total_refunded,
            by_reason,
            top_returned_products,
        })
    }

    pub async fn get_demand_forecast_async(
        &self,
        skus: Option<Vec<String>>,
        days_ahead: u32,
    ) -> Result<Vec<DemandForecast>> {
        use rust_decimal::prelude::ToPrimitive;

        let days_back = 30i64;
        let start = Utc::now() - Duration::days(days_back);

        let mut sku_params: Vec<String> = Vec::new();
        let where_clause = match &skus {
            Some(sku_list) if !sku_list.is_empty() => {
                let placeholders = (0..sku_list.len())
                    .map(|idx| format!("${}", idx + 2))
                    .collect::<Vec<_>>()
                    .join(", ");
                sku_params = sku_list.clone();
                format!("WHERE ii.sku IN ({})", placeholders)
            }
            _ => String::new(),
        };

        // Aggregate balances and sales in separate subqueries so multi-location
        // SKUs never emit duplicate rows or multiply demand via a Cartesian join,
        // and keep exact NUMERIC quantities without coercing through f64.
        let sql = format!(
            r#"
            SELECT
                ii.sku,
                ii.name,
                COALESCE(s.total_sold, 0) as total_sold,
                COALESCE(b.available_stock, 0) as current_stock
            FROM inventory_items ii
            LEFT JOIN (
                SELECT
                    item_id,
                    COALESCE(SUM(quantity_on_hand), 0) - COALESCE(SUM(quantity_allocated), 0) as available_stock
                FROM inventory_balances
                GROUP BY item_id
            ) b ON ii.id = b.item_id
            LEFT JOIN (
                SELECT
                    item_id,
                    COALESCE(SUM(ABS(quantity)), 0) as total_sold
                FROM inventory_transactions
                WHERE transaction_type = 'sale' AND created_at >= $1
                GROUP BY item_id
            ) s ON ii.id = s.item_id
            {}
            "#,
            where_clause
        );

        let mut query = sqlx::query_as::<_, (String, String, Decimal, Decimal)>(&sql).bind(start);
        for sku in sku_params {
            query = query.bind(sku);
        }
        let rows = query.fetch_all(&self.pool).await.map_err(map_db_error)?;

        let days_back_dec = Decimal::from(days_back);
        let low_stock_cutoff = Decimal::from(50);
        let rising_threshold = Decimal::ONE;
        let falling_threshold = Decimal::new(5, 1);

        let mut results: Vec<DemandForecast> = rows
            .into_iter()
            .filter_map(|(sku, name, total_sold, current_stock_dec)| {
                let avg_daily_dec = total_sold / days_back_dec;
                if !(avg_daily_dec > Decimal::ZERO || current_stock_dec < low_stock_cutoff) {
                    return None;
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

                Some(DemandForecast {
                    sku,
                    name,
                    average_daily_demand: avg_daily_dec,
                    forecasted_demand: forecasted,
                    confidence: Decimal::new(7, 1),
                    current_stock: current_stock_dec,
                    days_until_stockout,
                    recommended_reorder_qty: if days_until_stockout.is_some_and(|d| d < 14) {
                        Some(avg_daily_dec * Decimal::from(30))
                    } else {
                        None
                    },
                    recommended_reorder_date: None,
                    trend,
                })
            })
            .collect();

        results.sort_by(|a, b| {
            b.average_daily_demand.cmp(&a.average_daily_demand).then_with(|| a.sku.cmp(&b.sku))
        });
        results.truncate(50);

        Ok(results)
    }

    pub async fn get_revenue_forecast_async(
        &self,
        periods_ahead: u32,
        granularity: TimeGranularity,
    ) -> Result<Vec<RevenueForecast>> {
        let days_back = match granularity {
            TimeGranularity::Day => 90,
            TimeGranularity::Week => 180,
            TimeGranularity::Month => 365,
            _ => 365,
        };

        let start = Utc::now() - Duration::days(days_back);
        let date_format = match granularity {
            TimeGranularity::Day => "YYYY-MM-DD",
            TimeGranularity::Week => "IYYY-\"W\"IW",
            TimeGranularity::Month => "YYYY-MM",
            _ => "YYYY-MM",
        };

        let sql = format!(
            r#"
            SELECT AVG(period_revenue) FROM (
                SELECT SUM(total_amount) as period_revenue
                FROM orders
                WHERE created_at >= $1
                  AND status NOT IN ('cancelled', 'refunded')
                GROUP BY to_char(created_at, '{}')
            ) t
            "#,
            date_format
        );

        let avg_revenue: Option<Decimal> = sqlx::query_scalar(&sql)
            .bind(start)
            .fetch_one(&self.pool)
            .await
            .map_err(map_db_error)?;

        let avg_revenue_dec = avg_revenue.unwrap_or(Decimal::ZERO);
        let variance = Decimal::new(15, 2);
        let one = Decimal::ONE;

        let results: Vec<RevenueForecast> = (1..=periods_ahead)
            .map(|i| {
                let period_label = format!("Period +{}", i);
                let lower = avg_revenue_dec * (one - variance);
                let upper = avg_revenue_dec * (one + variance);

                RevenueForecast {
                    period: period_label,
                    forecasted_revenue: avg_revenue_dec,
                    lower_bound: lower,
                    upper_bound: upper,
                    confidence_level: Decimal::new(8, 1),
                    based_on_periods: (days_back / 30) as u32,
                }
            })
            .collect();

        Ok(results)
    }
}

impl AnalyticsRepository for PgAnalyticsRepository {
    fn get_sales_summary(&self, query: AnalyticsQuery) -> Result<SalesSummary> {
        super::block_on(self.get_sales_summary_async(query))
    }

    fn get_revenue_by_period(&self, query: AnalyticsQuery) -> Result<Vec<RevenueByPeriod>> {
        super::block_on(self.get_revenue_by_period_async(query))
    }

    fn get_top_products(&self, query: AnalyticsQuery) -> Result<Vec<TopProduct>> {
        super::block_on(self.get_top_products_async(query))
    }

    fn get_product_performance(&self, query: AnalyticsQuery) -> Result<Vec<ProductPerformance>> {
        super::block_on(self.get_product_performance_async(query))
    }

    fn get_customer_metrics(&self, query: AnalyticsQuery) -> Result<CustomerMetrics> {
        super::block_on(self.get_customer_metrics_async(query))
    }

    fn get_top_customers(&self, query: AnalyticsQuery) -> Result<Vec<TopCustomer>> {
        super::block_on(self.get_top_customers_async(query))
    }

    fn get_inventory_health(&self) -> Result<InventoryHealth> {
        super::block_on(self.get_inventory_health_async())
    }

    fn get_low_stock_items(&self, threshold: Option<Decimal>) -> Result<Vec<LowStockItem>> {
        super::block_on(self.get_low_stock_items_async(threshold))
    }

    fn get_inventory_movement(&self, query: AnalyticsQuery) -> Result<Vec<InventoryMovement>> {
        super::block_on(self.get_inventory_movement_async(query))
    }

    fn get_order_status_breakdown(&self, query: AnalyticsQuery) -> Result<OrderStatusBreakdown> {
        super::block_on(self.get_order_status_breakdown_async(query))
    }

    fn get_fulfillment_metrics(&self, query: AnalyticsQuery) -> Result<FulfillmentMetrics> {
        super::block_on(self.get_fulfillment_metrics_async(query))
    }

    fn get_return_metrics(&self, query: AnalyticsQuery) -> Result<ReturnMetrics> {
        super::block_on(self.get_return_metrics_async(query))
    }

    fn get_demand_forecast(
        &self,
        skus: Option<Vec<String>>,
        days_ahead: u32,
    ) -> Result<Vec<DemandForecast>> {
        super::block_on(self.get_demand_forecast_async(skus, days_ahead))
    }

    fn get_revenue_forecast(
        &self,
        periods_ahead: u32,
        granularity: TimeGranularity,
    ) -> Result<Vec<RevenueForecast>> {
        super::block_on(self.get_revenue_forecast_async(periods_ahead, granularity))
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
