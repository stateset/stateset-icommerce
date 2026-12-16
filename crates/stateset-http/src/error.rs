//! HTTP error types mapping domain errors to HTTP status codes.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use stateset_core::CommerceError;
use utoipa::ToSchema;

/// HTTP error wrapper that maps domain errors to appropriate HTTP responses.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum HttpError {
    /// Resource not found (HTTP 404).
    #[error("Not found: {0}")]
    NotFound(String),

    /// Bad request / validation failure (HTTP 400).
    #[error("Bad request: {0}")]
    BadRequest(String),

    /// Conflict (HTTP 409).
    #[error("Conflict: {0}")]
    Conflict(String),

    /// Internal server error (HTTP 500).
    #[error("Internal error: {0}")]
    InternalError(String),

    /// Unauthorized (HTTP 401).
    #[error("Unauthorized: {0}")]
    Unauthorized(String),

    /// Forbidden (HTTP 403).
    #[error("Forbidden: {0}")]
    Forbidden(String),

    /// Validation error with field-level detail (HTTP 422).
    #[error("Validation error: {0}")]
    ValidationError(String),

    /// Too many requests (HTTP 429).
    #[error("Too many requests: {0}")]
    TooManyRequests(String),

    /// The request path is under `/api/v1` but has no authorization mapping
    /// (HTTP 403). Authorization fails closed rather than letting the request
    /// through unchecked; see `ServerBuilder::allow_unmapped_authz_routes`.
    #[error("Forbidden: {0}")]
    UnmappedRoute(String),

    /// A published commerce invariant was violated.
    ///
    /// Carries the stable invariant code from
    /// [`CommerceError::invariant_code`] alongside the status and short code
    /// the equivalent untyped error would have produced, so adding an
    /// invariant code never changes an existing response's status or `code`.
    /// See `docs/src/advanced/invariants.md`.
    #[error("{message}")]
    InvariantViolation {
        /// Stable invariant code, e.g. `commerce.refund.exceeds_captured`.
        invariant: &'static str,
        /// The short error code this error would otherwise have carried.
        code: &'static str,
        /// The HTTP status this error would otherwise have carried.
        status: StatusCode,
        /// The fully formatted human-readable message.
        message: String,
    },
}

/// Response message for every [`HttpError::InternalError`]; the detail is
/// logged, never returned.
pub(crate) const INTERNAL_ERROR_PUBLIC_MESSAGE: &str = "Internal error: the request could not be completed; quote the x-request-id response header when reporting it";

/// JSON body for error responses.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ErrorBody {
    error: ErrorDetail,
}

/// Inner detail of the error response.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ErrorDetail {
    code: String,
    message: String,
    /// Stable commerce-invariant code, present only when the failure violated
    /// a published invariant (see `docs/src/advanced/invariants.md`).
    #[serde(skip_serializing_if = "Option::is_none")]
    invariant: Option<&'static str>,
}

impl HttpError {
    /// The HTTP status code for this error.
    #[must_use]
    pub const fn status_code(&self) -> StatusCode {
        match self {
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::InternalError(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Self::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            Self::Forbidden(_) => StatusCode::FORBIDDEN,
            Self::ValidationError(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::TooManyRequests(_) => StatusCode::TOO_MANY_REQUESTS,
            Self::UnmappedRoute(_) => StatusCode::FORBIDDEN,
            Self::InvariantViolation { status, .. } => *status,
        }
    }

    /// The short error code string.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::NotFound(_) => "not_found",
            Self::BadRequest(_) => "bad_request",
            Self::Conflict(_) => "conflict",
            Self::InternalError(_) => "internal_error",
            Self::Unauthorized(_) => "unauthorized",
            Self::Forbidden(_) => "forbidden",
            Self::ValidationError(_) => "validation_error",
            Self::TooManyRequests(_) => "too_many_requests",
            Self::UnmappedRoute(_) => "authz_unmapped_route",
            Self::InvariantViolation { code, .. } => code,
        }
    }

    /// The stable commerce-invariant code, when this error is an invariant
    /// violation. See [`CommerceError::invariant_code`].
    #[must_use]
    pub const fn invariant_code(&self) -> Option<&'static str> {
        match self {
            Self::InvariantViolation { invariant, .. } => Some(invariant),
            _ => None,
        }
    }
}

impl IntoResponse for HttpError {
    fn into_response(self) -> Response {
        let status = self.status_code();
        // Internal failures carry storage detail (table names, driver
        // messages, file paths). Log it server-side, where the request span
        // holds the `x-request-id` the client also receives, and send only a
        // generic message.
        let message = if let Self::InternalError(detail) = &self {
            tracing::error!(error = %detail, "internal error while handling request");
            INTERNAL_ERROR_PUBLIC_MESSAGE.to_string()
        } else {
            self.to_string()
        };
        let body = ErrorBody {
            error: ErrorDetail {
                code: self.code().to_string(),
                message,
                invariant: self.invariant_code(),
            },
        };
        (status, axum::Json(body)).into_response()
    }
}

/// Largest plain-text rejection body rewritten into an [`ErrorBody`].
const MAX_REJECTION_BODY_BYTES: usize = 8 * 1024;

/// Rewrite axum's plain-text extractor rejections into the API's JSON error
/// contract.
///
/// Malformed JSON, a wrong `Content-Type`, an unparsable `Path<Uuid>` or an
/// oversized body are rejected by extractors before a handler runs, and axum
/// answers those with a `text/plain` body. Clients of this API parse
/// `{"error": {"code", "message"}}` on every error, so any `text/plain` 4xx
/// is re-wrapped with its status and message intact.
pub(crate) async fn json_client_errors(response: Response) -> Response {
    let status = response.status();
    let content_type = response
        .headers()
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok());
    let is_plain_text = content_type.is_some_and(|value| value.starts_with("text/plain"));
    let is_non_json_timeout = status == StatusCode::REQUEST_TIMEOUT
        && !content_type.is_some_and(|value| value.starts_with("application/json"));
    if !status.is_client_error() || (!is_plain_text && !is_non_json_timeout) {
        return response;
    }
    let (parts, body) = response.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, MAX_REJECTION_BODY_BYTES).await else {
        return (parts.status, parts.headers).into_response();
    };
    let code = match status {
        StatusCode::BAD_REQUEST => "bad_request",
        StatusCode::REQUEST_TIMEOUT => "request_timeout",
        StatusCode::PAYLOAD_TOO_LARGE => "payload_too_large",
        StatusCode::UNSUPPORTED_MEDIA_TYPE => "unsupported_media_type",
        StatusCode::UNPROCESSABLE_ENTITY => "validation_error",
        _ => "client_error",
    };
    let message = if bytes.is_empty() && status == StatusCode::REQUEST_TIMEOUT {
        "Request timed out".to_string()
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let body =
        ErrorBody { error: ErrorDetail { code: code.to_string(), message, invariant: None } };
    let mut rewritten = (status, axum::Json(body)).into_response();
    // Keep response metadata other layers set (request id, CORS, rate limit).
    for (name, value) in &parts.headers {
        if name != axum::http::header::CONTENT_TYPE && name != axum::http::header::CONTENT_LENGTH {
            rewritten.headers_mut().insert(name.clone(), value.clone());
        }
    }
    rewritten
}

impl From<CommerceError> for HttpError {
    fn from(err: CommerceError) -> Self {
        // An invariant violation keeps the status and short code it would have
        // had anyway, and adds the stable code an agent can branch on.
        if let Some(invariant) = err.invariant_code() {
            let classified = Self::classify(err);
            return Self::InvariantViolation {
                invariant,
                code: classified.code(),
                status: classified.status_code(),
                message: classified.to_string(),
            };
        }
        Self::classify(err)
    }
}

impl HttpError {
    /// Map a [`CommerceError`] onto its HTTP shape, ignoring invariant codes.
    fn classify(err: CommerceError) -> Self {
        if err.is_not_found() {
            return Self::NotFound(err.to_string());
        }
        if err.is_conflict() {
            return Self::Conflict(err.to_string());
        }
        if err.is_validation() {
            return Self::ValidationError(err.to_string());
        }
        match err {
            CommerceError::NotPermitted(msg) => Self::Forbidden(msg),
            CommerceError::OrderCannotBeCancelled(msg) => Self::BadRequest(msg),
            CommerceError::OrderCannotBeRefunded(msg) => Self::BadRequest(msg),
            CommerceError::InvalidOrderStatusTransition { from, to } => {
                Self::BadRequest(format!("Invalid status transition from {from} to {to}"))
            }
            CommerceError::ReturnCannotBeApproved(msg) => Self::BadRequest(msg),
            CommerceError::ReturnPeriodExpired => {
                Self::BadRequest("Return period expired".to_string())
            }
            CommerceError::ItemNotEligibleForReturn => {
                Self::BadRequest("Item not eligible for return".to_string())
            }
            CommerceError::InsufficientStock { sku, requested, available } => {
                Self::BadRequest(format!(
                    "Insufficient stock for SKU {sku}: requested {requested}, available {available}"
                ))
            }
            CommerceError::ShipmentExceedsOrdered { order_item_id, requested, remaining } => {
                Self::BadRequest(format!(
                    "Shipment exceeds ordered quantity for order item {order_item_id}: requested {requested}, remaining {remaining}"
                ))
            }
            CommerceError::CustomerNotActive => {
                Self::BadRequest("Customer is not active".to_string())
            }
            CommerceError::ProductNotPurchasable => {
                Self::BadRequest("Product is not purchasable".to_string())
            }
            _ => Self::InternalError(err.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn not_found_status() {
        let err = HttpError::NotFound("order 123".into());
        assert_eq!(err.status_code(), StatusCode::NOT_FOUND);
        assert_eq!(err.code(), "not_found");
    }

    #[test]
    fn bad_request_status() {
        let err = HttpError::BadRequest("invalid input".into());
        assert_eq!(err.status_code(), StatusCode::BAD_REQUEST);
        assert_eq!(err.code(), "bad_request");
    }

    #[test]
    fn conflict_status() {
        let err = HttpError::Conflict("duplicate".into());
        assert_eq!(err.status_code(), StatusCode::CONFLICT);
        assert_eq!(err.code(), "conflict");
    }

    #[test]
    fn internal_error_status() {
        let err = HttpError::InternalError("boom".into());
        assert_eq!(err.status_code(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(err.code(), "internal_error");
    }

    #[tokio::test]
    async fn internal_error_body_hides_storage_detail() {
        let err = HttpError::from(CommerceError::DatabaseError(
            "Query failed on orders: no such column: secret at /var/lib/tenants/acme.db".into(),
        ));
        let response = err.into_response();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.expect("body");
        let body = String::from_utf8(bytes.to_vec()).expect("utf8");
        assert!(body.contains("internal_error"), "{body}");
        assert!(!body.contains("orders"), "{body}");
        assert!(!body.contains("/var/lib"), "{body}");
        assert!(!body.contains("no such column"), "{body}");
    }

    #[test]
    fn unauthorized_status() {
        let err = HttpError::Unauthorized("no token".into());
        assert_eq!(err.status_code(), StatusCode::UNAUTHORIZED);
        assert_eq!(err.code(), "unauthorized");
    }

    #[test]
    fn forbidden_status() {
        let err = HttpError::Forbidden("denied".into());
        assert_eq!(err.status_code(), StatusCode::FORBIDDEN);
        assert_eq!(err.code(), "forbidden");
    }

    #[tokio::test]
    async fn plain_text_rejections_become_json_errors() {
        use axum::Router;
        use axum::extract::Path;
        use axum::routing::post;
        use tower::ServiceExt;

        async fn handler(
            Path(_id): Path<uuid::Uuid>,
            axum::Json(_body): axum::Json<serde_json::Value>,
        ) {
        }
        let app = Router::new()
            .route("/things/{id}", post(handler))
            .layer(axum::middleware::map_response(json_client_errors));

        let request = |uri: &str, body: &'static str| {
            axum::http::Request::post(uri)
                .header("content-type", "application/json")
                .body(axum::body::Body::from(body))
                .unwrap()
        };
        for (uri, body, status) in [
            ("/things/not-a-uuid", "{}", StatusCode::BAD_REQUEST),
            ("/things/00000000-0000-0000-0000-000000000001", "{not json", StatusCode::BAD_REQUEST),
        ] {
            let response = app.clone().oneshot(request(uri, body)).await.unwrap();
            assert_eq!(response.status(), status);
            assert!(
                response.headers()[axum::http::header::CONTENT_TYPE]
                    .to_str()
                    .unwrap()
                    .starts_with("application/json")
            );
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
            let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(json["error"]["code"], "bad_request");
            assert!(!json["error"]["message"].as_str().unwrap().is_empty());
        }
    }

    #[tokio::test]
    async fn unmapped_route_is_403_with_distinct_code() {
        let err = HttpError::UnmappedRoute("HEAD /api/v1/orders is not mapped".into());
        assert_eq!(err.status_code(), StatusCode::FORBIDDEN);
        assert_eq!(err.code(), "authz_unmapped_route");
        let response = err.into_response();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["error"]["code"], "authz_unmapped_route");
        assert!(json["error"]["message"].as_str().unwrap().starts_with("Forbidden: "));
    }

    #[test]
    fn validation_error_status() {
        let err = HttpError::ValidationError("email invalid".into());
        assert_eq!(err.status_code(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(err.code(), "validation_error");
    }

    #[test]
    fn too_many_requests_status() {
        let err = HttpError::TooManyRequests("rate limit exceeded".into());
        assert_eq!(err.status_code(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(err.code(), "too_many_requests");
    }

    #[test]
    fn commerce_not_found_maps_to_not_found() {
        let ce = CommerceError::OrderNotFound(uuid::Uuid::nil());
        let he: HttpError = ce.into();
        assert_eq!(he.status_code(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn commerce_conflict_maps_to_conflict() {
        let ce = CommerceError::DuplicateSku("SKU-1".into());
        let he: HttpError = ce.into();
        assert_eq!(he.status_code(), StatusCode::CONFLICT);
    }

    #[test]
    fn commerce_validation_maps_to_validation() {
        let ce = CommerceError::ValidationError("bad field".into());
        let he: HttpError = ce.into();
        assert_eq!(he.status_code(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[test]
    fn commerce_not_permitted_maps_to_forbidden() {
        let ce = CommerceError::NotPermitted("no access".into());
        let he: HttpError = ce.into();
        assert_eq!(he.status_code(), StatusCode::FORBIDDEN);
    }

    #[test]
    fn commerce_cancel_error_maps_to_bad_request() {
        let ce = CommerceError::OrderCannotBeCancelled("shipped".into());
        let he: HttpError = ce.into();
        assert_eq!(he.status_code(), StatusCode::BAD_REQUEST);
    }

    #[test]
    fn commerce_insufficient_stock_maps_to_bad_request() {
        let ce = CommerceError::InsufficientStock {
            sku: "ABC".into(),
            requested: "10".into(),
            available: "2".into(),
        };
        let he: HttpError = ce.into();
        assert_eq!(he.status_code(), StatusCode::BAD_REQUEST);
    }

    #[test]
    fn commerce_internal_maps_to_internal() {
        let ce = CommerceError::Internal("panic".into());
        let he: HttpError = ce.into();
        assert_eq!(he.status_code(), StatusCode::INTERNAL_SERVER_ERROR);
    }

    #[test]
    fn error_into_response_is_json() {
        let err = HttpError::NotFound("widget".into());
        let response = err.into_response();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        let content_type =
            response.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("");
        assert!(content_type.contains("application/json"));
    }

    #[test]
    fn error_body_json_structure() {
        let body = super::ErrorBody {
            error: super::ErrorDetail {
                code: "not_found".into(),
                message: "Order not found".into(),
                invariant: None,
            },
        };
        let json = serde_json::to_value(&body).unwrap();
        assert_eq!(json["error"]["code"], "not_found");
        assert_eq!(json["error"]["message"], "Order not found");
        // Absent, not null, when the failure is not an invariant violation.
        assert!(json["error"].get("invariant").is_none());
    }

    #[test]
    fn invariant_code_surfaces_in_error_body() {
        let err = HttpError::from(CommerceError::RefundExceedsCaptured {
            payment_id: uuid::Uuid::nil(),
            captured: "100.00".into(),
            already_refunded: "100.00".into(),
            requested: "1.00".into(),
        });
        // Status and short code are unchanged from the untyped ValidationError.
        assert_eq!(err.status_code(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(err.code(), "validation_error");
        assert_eq!(err.invariant_code(), Some("commerce.refund.exceeds_captured"));

        let body = ErrorBody {
            error: ErrorDetail {
                code: err.code().to_string(),
                message: err.to_string(),
                invariant: err.invariant_code(),
            },
        };
        let json = serde_json::to_value(&body).unwrap();
        assert_eq!(json["error"]["invariant"], "commerce.refund.exceeds_captured");
    }

    #[test]
    fn invariant_errors_keep_their_original_status() {
        for (err, status, code, invariant) in [
            (
                CommerceError::CaptureExceedsOrderTotal {
                    order_id: uuid::Uuid::nil(),
                    order_total: "10.00".into(),
                    already_captured: "10.00".into(),
                    requested: "1.00".into(),
                },
                StatusCode::UNPROCESSABLE_ENTITY,
                "validation_error",
                "commerce.capture.exceeds_order_total",
            ),
            (
                CommerceError::ReturnOrderNotShipped {
                    order_id: uuid::Uuid::nil(),
                    status: "pending".into(),
                },
                StatusCode::UNPROCESSABLE_ENTITY,
                "validation_error",
                "commerce.return.order_not_shipped",
            ),
            (
                CommerceError::ReturnExceedsReturnable {
                    order_item_id: uuid::Uuid::nil(),
                    basis: "shipped",
                    returnable: 1,
                    already_returned: 1,
                    requested: 1,
                },
                StatusCode::UNPROCESSABLE_ENTITY,
                "validation_error",
                "commerce.return.exceeds_shipped",
            ),
            (
                CommerceError::InsufficientStock {
                    sku: "SKU-1".into(),
                    requested: "5".into(),
                    available: "1".into(),
                },
                StatusCode::BAD_REQUEST,
                "bad_request",
                "commerce.inventory.insufficient_available",
            ),
        ] {
            let http = HttpError::from(err);
            assert_eq!(http.status_code(), status);
            assert_eq!(http.code(), code);
            assert_eq!(http.invariant_code(), Some(invariant));
        }
    }

    #[test]
    fn debug_impl_exists() {
        let err = HttpError::NotFound("x".into());
        let dbg = format!("{err:?}");
        assert!(dbg.contains("NotFound"));
    }

    #[tokio::test]
    async fn empty_408_timeout_becomes_json_error() {
        let mut raw = StatusCode::REQUEST_TIMEOUT.into_response();
        raw.headers_mut().insert("x-request-id", "req-timeout-1".parse().unwrap());
        let rewritten = json_client_errors(raw).await;
        assert_eq!(rewritten.status(), StatusCode::REQUEST_TIMEOUT);
        assert_eq!(
            rewritten.headers().get("x-request-id").and_then(|v| v.to_str().ok()),
            Some("req-timeout-1")
        );
        let bytes = axum::body::to_bytes(rewritten.into_body(), 1024).await.unwrap();
        let parsed: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(parsed["error"]["code"], "request_timeout");
        assert_eq!(parsed["error"]["message"], "Request timed out");
    }
}
