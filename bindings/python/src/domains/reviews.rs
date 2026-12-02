#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Product reviews
// ============================================================================

#[pyclass]
pub struct Review {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) product_id: String,
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) rating: u32,
    #[pyo3(get)]
    pub(crate) title: Option<String>,
    #[pyo3(get)]
    pub(crate) body: Option<String>,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) verified_purchase: bool,
    #[pyo3(get)]
    pub(crate) helpful_count: u32,
    #[pyo3(get)]
    pub(crate) reported_count: u32,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::Review> for Review {
    fn from(r: stateset_core::Review) -> Self {
        Self {
            id: r.id.to_string(),
            product_id: r.product_id.to_string(),
            customer_id: r.customer_id.to_string(),
            rating: u32::from(r.rating),
            title: r.title,
            body: r.body,
            status: format!("{}", r.status),
            verified_purchase: r.verified_purchase,
            helpful_count: r.helpful_count,
            reported_count: r.reported_count,
            created_at: r.created_at.to_rfc3339(),
            updated_at: r.updated_at.to_rfc3339(),
        }
    }
}

#[pyclass]
pub struct ReviewSummary {
    #[pyo3(get)]
    pub(crate) product_id: String,
    #[pyo3(get)]
    pub(crate) average_rating: f64,
    #[pyo3(get)]
    pub(crate) total_reviews: u64,
    /// Counts for 1..5 stars (index 0 = 1 star)
    #[pyo3(get)]
    pub(crate) rating_distribution: Vec<u32>,
}

impl From<stateset_core::ReviewSummary> for ReviewSummary {
    fn from(s: stateset_core::ReviewSummary) -> Self {
        Self {
            product_id: s.product_id.to_string(),
            average_rating: s.average_rating,
            total_reviews: s.total_reviews,
            rating_distribution: s.rating_distribution.to_vec(),
        }
    }
}

#[pyclass]
pub struct Reviews {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Reviews {
    /// Whether the reviews backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.reviews().is_supported())
    }

    /// Create a product review. `rating` is a star rating 1–5.
    #[pyo3(signature = (product_id, customer_id, rating, title=None, body=None, verified_purchase=false))]
    fn create(
        &self,
        product_id: String,
        customer_id: String,
        rating: u32,
        title: Option<String>,
        body: Option<String>,
        verified_purchase: bool,
    ) -> PyResult<Review> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let product_uuid: uuid::Uuid =
            product_id.parse().map_err(|_| PyValueError::new_err("Invalid product UUID"))?;
        let customer_uuid: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let rating = u8::try_from(rating)
            .map_err(|_| PyValueError::new_err("rating must be between 1 and 5"))?;
        let review = commerce
            .reviews()
            .create(stateset_core::CreateReview {
                product_id: product_uuid.into(),
                customer_id: customer_uuid.into(),
                rating,
                title,
                body,
                verified_purchase,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create review: {}", e)))?;
        Ok(review.into())
    }

    /// Get a review by ID.
    fn get(&self, id: String) -> PyResult<Option<Review>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let review = commerce
            .reviews()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get review: {}", e)))?;
        Ok(review.map(Into::into))
    }

    /// Update a review's rating, title, body, and/or moderation status
    /// (pending, approved, rejected, flagged).
    #[pyo3(signature = (id, rating=None, title=None, body=None, status=None))]
    fn update(
        &self,
        id: String,
        rating: Option<u32>,
        title: Option<String>,
        body: Option<String>,
        status: Option<String>,
    ) -> PyResult<Review> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let rating = match rating {
            Some(r) => Some(
                u8::try_from(r)
                    .map_err(|_| PyValueError::new_err("rating must be between 1 and 5"))?,
            ),
            None => None,
        };
        let status = match status.as_deref() {
            Some(s) => Some(
                s.parse::<stateset_core::ReviewStatus>()
                    .map_err(|_| PyValueError::new_err("Invalid review status"))?,
            ),
            None => None,
        };
        let review = commerce
            .reviews()
            .update(
                uuid.into(),
                stateset_core::UpdateReview {
                    rating,
                    title: title.map(Some),
                    body: body.map(Some),
                    status,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update review: {}", e)))?;
        Ok(review.into())
    }

    /// List reviews, optionally filtered.
    #[pyo3(signature = (product_id=None, customer_id=None, status=None, min_rating=None, verified_only=None, limit=None, offset=None))]
    #[allow(clippy::too_many_arguments)]
    fn list(
        &self,
        product_id: Option<String>,
        customer_id: Option<String>,
        status: Option<String>,
        min_rating: Option<u32>,
        verified_only: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<Review>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let product_id = match product_id.as_deref() {
            Some(s) => Some(
                s.parse::<uuid::Uuid>()
                    .map_err(|_| PyValueError::new_err("Invalid product UUID"))?
                    .into(),
            ),
            None => None,
        };
        let customer_id = match customer_id.as_deref() {
            Some(s) => Some(
                s.parse::<uuid::Uuid>()
                    .map_err(|_| PyValueError::new_err("Invalid customer UUID"))?
                    .into(),
            ),
            None => None,
        };
        let status = match status.as_deref() {
            Some(s) => Some(
                s.parse::<stateset_core::ReviewStatus>()
                    .map_err(|_| PyValueError::new_err("Invalid review status"))?,
            ),
            None => None,
        };
        let min_rating = match min_rating {
            Some(r) => Some(
                u8::try_from(r).map_err(|_| PyValueError::new_err("min_rating out of range"))?,
            ),
            None => None,
        };
        let reviews = commerce
            .reviews()
            .list(stateset_core::ReviewFilter {
                product_id,
                customer_id,
                status,
                min_rating,
                verified_only,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list reviews: {}", e)))?;
        Ok(reviews.into_iter().map(Into::into).collect())
    }

    /// Delete a review.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        commerce
            .reviews()
            .delete(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete review: {}", e)))?;
        Ok(())
    }

    /// Aggregate rating summary for a product (average, total, star distribution).
    fn get_summary(&self, product_id: String) -> PyResult<ReviewSummary> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            product_id.parse().map_err(|_| PyValueError::new_err("Invalid product UUID"))?;
        let summary = commerce
            .reviews()
            .get_summary(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get review summary: {}", e)))?;
        Ok(summary.into())
    }

    /// Increment the helpful counter on a review.
    fn mark_helpful(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        commerce.reviews().mark_helpful(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to mark review helpful: {}", e))
        })?;
        Ok(())
    }

    /// Increment the reported counter on a review.
    fn mark_reported(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        commerce.reviews().mark_reported(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to mark review reported: {}", e))
        })?;
        Ok(())
    }
}
