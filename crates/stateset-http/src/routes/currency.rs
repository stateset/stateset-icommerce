//! Currency and exchange rate endpoints.

use crate::error::{ErrorBody, HttpError};
use crate::state::{AppState, tenant_id_from_headers};
use axum::{
    Json, Router,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::str::FromStr;
use utoipa::{IntoParams, ToSchema};

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub(crate) struct SetExchangeRateRequest {
    pub base_currency: String,
    pub quote_currency: String,
    #[schema(value_type = String)]
    pub rate: Decimal,
    #[serde(default)]
    pub source: Option<String>,
    /// Optional effective date (`YYYY-MM-DD`) for historical rate entry.
    #[serde(default)]
    pub effective_date: Option<String>,
    /// Optional effective timestamp (RFC3339) for historical rate entry.
    #[serde(default)]
    pub rate_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub(crate) struct ConvertCurrencyRequest {
    #[schema(value_type = String)]
    pub amount: Decimal,
    pub base_currency: String,
    pub quote_currency: String,
}

#[derive(Debug, Clone, Deserialize, Default, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct RateFilterParams {
    pub base_currency: Option<String>,
    pub quote_currency: Option<String>,
    /// Optional historical date (`YYYY-MM-DD`); when provided alongside
    /// `base_currency` and `quote_currency`, returns the effective rate as of that date.
    pub as_of_date: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub(crate) struct ExchangeRateResponse {
    pub base_currency: String,
    pub quote_currency: String,
    #[schema(value_type = String)]
    pub rate: Decimal,
    pub rate_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub(crate) struct ExchangeRateListResponse {
    pub rates: Vec<ExchangeRateResponse>,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub(crate) struct ConversionResponse {
    #[schema(value_type = String)]
    pub original_amount: Decimal,
    pub base_currency: String,
    #[schema(value_type = String)]
    pub converted_amount: Decimal,
    pub quote_currency: String,
    #[schema(value_type = String)]
    pub rate: Decimal,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/currencies/rates", get(list_rates).post(set_rate))
        .route("/currencies/convert", post(convert_currency))
}

#[utoipa::path(get, path = "/api/v1/currencies/rates", tag = "currency",
    params(RateFilterParams),
    responses((status = 200, body = ExchangeRateListResponse)))]
#[tracing::instrument(skip(state, headers))]
pub(crate) async fn list_rates(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<RateFilterParams>,
) -> Result<Json<ExchangeRateListResponse>, HttpError> {
    let tid = tenant_id_from_headers(&headers);
    state
        .run_blocking(tid.as_deref(), move |c| {
            if let Some(as_of_str) = params.as_of_date.as_deref() {
                let as_of: chrono::NaiveDate = as_of_str.parse().map_err(|_| {
                    HttpError::BadRequest(format!(
                        "invalid as_of_date: {as_of_str} (expected YYYY-MM-DD)"
                    ))
                })?;
                let from = params
                    .base_currency
                    .as_deref()
                    .ok_or_else(|| {
                        HttpError::BadRequest("base_currency is required with as_of_date".into())
                    })
                    .and_then(|s| {
                        stateset_core::Currency::from_str(s).map_err(HttpError::BadRequest)
                    })?;
                let to = params
                    .quote_currency
                    .as_deref()
                    .ok_or_else(|| {
                        HttpError::BadRequest("quote_currency is required with as_of_date".into())
                    })
                    .and_then(|s| {
                        stateset_core::Currency::from_str(s).map_err(HttpError::BadRequest)
                    })?;
                let rates: Vec<_> = c
                    .currency()
                    .get_rate_as_of(from, to, as_of)?
                    .into_iter()
                    .map(|r| ExchangeRateResponse {
                        base_currency: r.base_currency.code().to_string(),
                        quote_currency: r.quote_currency.code().to_string(),
                        rate: r.rate,
                        rate_at: r.rate_at.to_rfc3339(),
                        updated_at: r.updated_at.to_rfc3339(),
                    })
                    .collect();
                let total = rates.len();
                return Ok(Json(ExchangeRateListResponse { rates, total }));
            }
            let filter = stateset_core::ExchangeRateFilter {
                base_currency: params.base_currency.and_then(|s| s.parse().ok()),
                quote_currency: params.quote_currency.and_then(|s| s.parse().ok()),
                limit: Some(crate::dto::resolve_limit(params.limit)),
                offset: params.offset,
                ..Default::default()
            };
            let rates = c.currency().list_rates(filter)?;
            let total = rates.len();
            Ok(Json(ExchangeRateListResponse {
                rates: rates
                    .into_iter()
                    .map(|r| ExchangeRateResponse {
                        base_currency: r.base_currency.code().to_string(),
                        quote_currency: r.quote_currency.code().to_string(),
                        rate: r.rate,
                        rate_at: r.rate_at.to_rfc3339(),
                        updated_at: r.updated_at.to_rfc3339(),
                    })
                    .collect(),
                total,
            }))
        })
        .await
}

#[utoipa::path(post, path = "/api/v1/currencies/rates", tag = "currency",
    request_body = SetExchangeRateRequest,
    responses((status = 201, body = ExchangeRateResponse), (status = 400, body = ErrorBody)))]
#[tracing::instrument(skip(state, headers, req))]
pub(crate) async fn set_rate(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<SetExchangeRateRequest>,
) -> Result<(StatusCode, Json<ExchangeRateResponse>), HttpError> {
    let tid = tenant_id_from_headers(&headers);
    state
        .run_blocking(tid.as_deref(), move |c| {
            let from = stateset_core::Currency::from_str(&req.base_currency)
                .map_err(HttpError::BadRequest)?;
            let to = stateset_core::Currency::from_str(&req.quote_currency)
                .map_err(HttpError::BadRequest)?;
            let input = stateset_core::SetExchangeRate {
                base_currency: from,
                quote_currency: to,
                rate: req.rate,
                source: req.source,
            };
            let explicit_rate_at = match (req.rate_at.as_deref(), req.effective_date.as_deref()) {
                (Some(ts), _) => Some(
                    chrono::DateTime::parse_from_rfc3339(ts)
                        .map(|dt| dt.with_timezone(&chrono::Utc))
                        .map_err(|_| {
                            HttpError::BadRequest(format!("invalid rate_at timestamp: {ts}"))
                        })?,
                ),
                (None, Some(d)) => {
                    let date: chrono::NaiveDate = d.parse().map_err(|_| {
                        HttpError::BadRequest(format!(
                            "invalid effective_date: {d} (expected YYYY-MM-DD)"
                        ))
                    })?;
                    Some(
                        date.and_hms_opt(0, 0, 0)
                            .ok_or_else(|| HttpError::BadRequest("invalid effective_date".into()))?
                            .and_utc(),
                    )
                }
                (None, None) => None,
            };
            let r = match explicit_rate_at {
                Some(ts) => c.currency().set_rate_at(input, ts)?,
                None => c.currency().set_rate(input)?,
            };
            Ok((
                StatusCode::CREATED,
                Json(ExchangeRateResponse {
                    base_currency: r.base_currency.code().to_string(),
                    quote_currency: r.quote_currency.code().to_string(),
                    rate: r.rate,
                    rate_at: r.rate_at.to_rfc3339(),
                    updated_at: r.updated_at.to_rfc3339(),
                }),
            ))
        })
        .await
}

#[utoipa::path(post, path = "/api/v1/currencies/convert", tag = "currency",
    request_body = ConvertCurrencyRequest,
    responses((status = 200, body = ConversionResponse), (status = 400, body = ErrorBody)))]
#[tracing::instrument(skip(state, headers, req))]
pub(crate) async fn convert_currency(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ConvertCurrencyRequest>,
) -> Result<Json<ConversionResponse>, HttpError> {
    let tid = tenant_id_from_headers(&headers);
    state
        .run_blocking(tid.as_deref(), move |c| {
            let from = stateset_core::Currency::from_str(&req.base_currency)
                .map_err(HttpError::BadRequest)?;
            let to = stateset_core::Currency::from_str(&req.quote_currency)
                .map_err(HttpError::BadRequest)?;
            let input = stateset_core::ConvertCurrency { amount: req.amount, from, to };
            let result = c.currency().convert(input)?;
            Ok(Json(ConversionResponse {
                original_amount: result.original_amount,
                base_currency: result.original_currency.code().to_string(),
                converted_amount: result.converted_amount,
                quote_currency: result.target_currency.code().to_string(),
                rate: result.rate,
            }))
        })
        .await
}
