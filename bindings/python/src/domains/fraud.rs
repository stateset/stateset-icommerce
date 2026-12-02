#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Fraud (risk assessment + rules)
// ============================================================================

fn parse_fraud_decision_py(value: &str) -> PyResult<stateset_core::FraudDecision> {
    value
        .parse::<stateset_core::FraudDecision>()
        .map_err(|_| PyValueError::new_err(format!("Invalid fraud decision: {value}")))
}

fn parse_fraud_signal_type_py(value: &str) -> PyResult<stateset_core::FraudSignalType> {
    value
        .parse::<stateset_core::FraudSignalType>()
        .map_err(|_| PyValueError::new_err(format!("Invalid fraud signal type: {value}")))
}

/// One fraud signal to submit with an assessment.
///
/// `signal_type` is a snake_case string: velocity_spike, address_mismatch,
/// high_value_first_order, geo_ip_anomaly, bin_country_mismatch,
/// device_fingerprint, proxy_vpn, disposable_email, payment_retries,
/// unusual_time. `score` is a confidence in the range 0.0 - 1.0.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct FraudSignalInput {
    #[pyo3(get)]
    pub(crate) signal_type: String,
    #[pyo3(get)]
    pub(crate) score: f64,
    #[pyo3(get)]
    pub(crate) details: String,
}

#[pymethods]
impl FraudSignalInput {
    #[new]
    #[pyo3(signature = (signal_type, score, details))]
    fn new(signal_type: String, score: f64, details: String) -> Self {
        Self { signal_type, score, details }
    }
}

/// A single fraud signal recorded against an order.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct FraudSignal {
    #[pyo3(get)]
    pub(crate) order_id: String,
    /// Snake-case signal type
    #[pyo3(get)]
    pub(crate) signal_type: String,
    /// Confidence score (0.0 - 1.0)
    #[pyo3(get)]
    pub(crate) score: f64,
    #[pyo3(get)]
    pub(crate) details: String,
    /// RFC3339 timestamp
    #[pyo3(get)]
    pub(crate) detected_at: String,
}

impl From<stateset_core::FraudSignal> for FraudSignal {
    fn from(signal: stateset_core::FraudSignal) -> Self {
        Self {
            order_id: signal.order_id.to_string(),
            signal_type: signal.signal_type.to_string(),
            score: signal.score,
            details: signal.details,
            detected_at: signal.detected_at.to_rfc3339(),
        }
    }
}

/// A fraud risk assessment for an order.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct FraudAssessment {
    #[pyo3(get)]
    pub(crate) order_id: String,
    /// Overall risk score (0.0 = safe, 1.0 = high risk)
    #[pyo3(get)]
    pub(crate) risk_score: f64,
    #[pyo3(get)]
    pub(crate) signals: Vec<FraudSignal>,
    /// accept, review, reject
    #[pyo3(get)]
    pub(crate) decision: String,
    #[pyo3(get)]
    pub(crate) reviewed_by: Option<String>,
    #[pyo3(get)]
    pub(crate) review_notes: Option<String>,
    /// True when the decision is review and no reviewer has acted yet
    #[pyo3(get)]
    pub(crate) needs_review: bool,
    /// RFC3339 timestamp
    #[pyo3(get)]
    pub(crate) created_at: String,
    /// RFC3339 timestamp
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::FraudAssessment> for FraudAssessment {
    fn from(assessment: stateset_core::FraudAssessment) -> Self {
        let needs_review = assessment.needs_review();
        Self {
            order_id: assessment.order_id.to_string(),
            risk_score: assessment.risk_score,
            signals: assessment.signals.into_iter().map(Into::into).collect(),
            decision: assessment.decision.to_string(),
            reviewed_by: assessment.reviewed_by,
            review_notes: assessment.review_notes,
            needs_review,
            created_at: assessment.created_at.to_rfc3339(),
            updated_at: assessment.updated_at.to_rfc3339(),
        }
    }
}

/// A configurable fraud detection rule.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct FraudRule {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) description: Option<String>,
    /// Snake-case signal type
    #[pyo3(get)]
    pub(crate) signal_type: String,
    /// Score threshold that triggers the rule (0.0 - 1.0)
    #[pyo3(get)]
    pub(crate) threshold: f64,
    /// accept, review, reject
    #[pyo3(get)]
    pub(crate) action: String,
    #[pyo3(get)]
    pub(crate) enabled: bool,
    /// RFC3339 timestamp
    #[pyo3(get)]
    pub(crate) created_at: String,
    /// RFC3339 timestamp
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::FraudRule> for FraudRule {
    fn from(rule: stateset_core::FraudRule) -> Self {
        Self {
            id: rule.id.to_string(),
            name: rule.name,
            description: rule.description,
            signal_type: rule.signal_type.to_string(),
            threshold: rule.threshold,
            action: rule.action.to_string(),
            enabled: rule.enabled,
            created_at: rule.created_at.to_rfc3339(),
            updated_at: rule.updated_at.to_rfc3339(),
        }
    }
}

/// Fraud operations: signal-based risk assessments, manual review, and
/// configurable rules. Enums cross as snake_case strings, timestamps as
/// RFC3339 strings.
#[pyclass]
pub struct Fraud {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Fraud {
    /// Whether the fraud backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.fraud().is_supported())
    }

    /// Create a fraud assessment for an order from a list of `FraudSignalInput`.
    #[pyo3(signature = (order_id, signals))]
    fn create_assessment(
        &self,
        order_id: String,
        signals: Vec<FraudSignalInput>,
    ) -> PyResult<FraudAssessment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let signals = signals
            .into_iter()
            .map(|s| -> PyResult<stateset_core::CreateFraudSignal> {
                Ok(stateset_core::CreateFraudSignal {
                    signal_type: parse_fraud_signal_type_py(&s.signal_type)?,
                    score: s.score,
                    details: s.details,
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        let assessment = commerce
            .fraud()
            .create_assessment(stateset_core::CreateFraudAssessment {
                order_id: parse_uuid_str(&order_id, "order_id")?.into(),
                signals,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create fraud assessment: {}", e))
            })?;
        Ok(assessment.into())
    }

    /// Get the fraud assessment for an order, if one exists.
    fn get_assessment(&self, order_id: String) -> PyResult<Option<FraudAssessment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&order_id, "order_id")?;
        let assessment = commerce.fraud().get_assessment(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get fraud assessment: {}", e))
        })?;
        Ok(assessment.map(Into::into))
    }

    /// List fraud assessments, optionally filtered.
    #[pyo3(signature = (
        decision=None,
        min_risk_score=None,
        unreviewed_only=None,
        limit=None,
        offset=None,
    ))]
    fn list_assessments(
        &self,
        decision: Option<String>,
        min_risk_score: Option<f64>,
        unreviewed_only: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<FraudAssessment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::FraudAssessmentFilter {
            decision: decision.as_deref().map(parse_fraud_decision_py).transpose()?,
            min_risk_score,
            unreviewed_only,
            limit,
            offset,
        };
        let assessments = commerce.fraud().list_assessments(filter).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list fraud assessments: {}", e))
        })?;
        Ok(assessments.into_iter().map(Into::into).collect())
    }

    /// Record a manual review decision on an assessment.
    #[pyo3(signature = (order_id, decision, reviewer, notes=None))]
    fn review_assessment(
        &self,
        order_id: String,
        decision: String,
        reviewer: String,
        notes: Option<String>,
    ) -> PyResult<FraudAssessment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&order_id, "order_id")?;
        let decision = parse_fraud_decision_py(&decision)?;
        let assessment =
            commerce.fraud().review_assessment(uuid.into(), decision, reviewer, notes).map_err(
                |e| PyRuntimeError::new_err(format!("Failed to review fraud assessment: {}", e)),
            )?;
        Ok(assessment.into())
    }

    /// Create a fraud rule.
    #[pyo3(signature = (name, signal_type, threshold, action, description=None))]
    fn create_rule(
        &self,
        name: String,
        signal_type: String,
        threshold: f64,
        action: String,
        description: Option<String>,
    ) -> PyResult<FraudRule> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let rule = commerce
            .fraud()
            .create_rule(stateset_core::CreateFraudRule {
                name,
                description,
                signal_type: parse_fraud_signal_type_py(&signal_type)?,
                threshold,
                action: parse_fraud_decision_py(&action)?,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create fraud rule: {}", e)))?;
        Ok(rule.into())
    }

    /// Get a fraud rule by ID.
    fn get_rule(&self, id: String) -> PyResult<Option<FraudRule>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "fraud_rule")?;
        let rule = commerce
            .fraud()
            .get_rule(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get fraud rule: {}", e)))?;
        Ok(rule.map(Into::into))
    }

    /// Update a fraud rule. Only the provided fields change.
    #[pyo3(signature = (id, name=None, description=None, threshold=None, action=None, enabled=None))]
    fn update_rule(
        &self,
        id: String,
        name: Option<String>,
        description: Option<String>,
        threshold: Option<f64>,
        action: Option<String>,
        enabled: Option<bool>,
    ) -> PyResult<FraudRule> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "fraud_rule")?;
        let rule = commerce
            .fraud()
            .update_rule(
                uuid.into(),
                stateset_core::UpdateFraudRule {
                    name,
                    description: description.map(Some),
                    threshold,
                    action: action.as_deref().map(parse_fraud_decision_py).transpose()?,
                    enabled,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update fraud rule: {}", e)))?;
        Ok(rule.into())
    }

    /// List fraud rules, optionally filtered.
    #[pyo3(signature = (signal_type=None, action=None, enabled=None, limit=None, offset=None))]
    fn list_rules(
        &self,
        signal_type: Option<String>,
        action: Option<String>,
        enabled: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<FraudRule>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::FraudRuleFilter {
            signal_type: signal_type.as_deref().map(parse_fraud_signal_type_py).transpose()?,
            action: action.as_deref().map(parse_fraud_decision_py).transpose()?,
            enabled,
            limit,
            offset,
        };
        let rules = commerce
            .fraud()
            .list_rules(filter)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list fraud rules: {}", e)))?;
        Ok(rules.into_iter().map(Into::into).collect())
    }

    /// Delete a fraud rule.
    fn delete_rule(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "fraud_rule")?;
        commerce
            .fraud()
            .delete_rule(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete fraud rule: {}", e)))
    }

    /// All currently enabled fraud rules.
    fn get_active_rules(&self) -> PyResult<Vec<FraudRule>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let rules = commerce.fraud().get_active_rules().map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get active fraud rules: {}", e))
        })?;
        Ok(rules.into_iter().map(Into::into).collect())
    }
}
