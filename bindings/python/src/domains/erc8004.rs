#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// ERC-8004 Trustless Agents (identity / reputation / validation)
// ============================================================================

fn parse_wallet_proof_type_py(s: &str) -> PyResult<stateset_core::AgentWalletProofType> {
    s.parse::<stateset_core::AgentWalletProofType>()
        .map_err(|_| PyValueError::new_err(format!("Invalid agent wallet proof type: {}", s)))
}

fn parse_i128_py(s: &str, field: &str) -> PyResult<i128> {
    s.parse::<i128>()
        .map_err(|_| PyValueError::new_err(format!("Invalid {field}: expected integer string")))
}

fn parse_u8_py(value: u32, field: &str) -> PyResult<u8> {
    u8::try_from(value).map_err(|_| PyValueError::new_err(format!("Invalid {field}: out of range")))
}

fn parse_u64_py(s: &str, field: &str) -> PyResult<u64> {
    s.parse::<u64>().map_err(|_| {
        PyValueError::new_err(format!("Invalid {field}: expected unsigned integer string"))
    })
}

/// An ERC-8004 agent identity record.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct AgentIdentity {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) agent_registry: String,
    #[pyo3(get)]
    pub(crate) agent_id: String,
    #[pyo3(get)]
    pub(crate) agent_uri: String,
    #[pyo3(get)]
    pub(crate) agent_wallet: Option<String>,
    #[pyo3(get)]
    pub(crate) owner_address: Option<String>,
    #[pyo3(get)]
    pub(crate) agent_card_id: Option<String>,
    /// JSON-encoded registration document
    #[pyo3(get)]
    pub(crate) registration: Option<String>,
    #[pyo3(get)]
    pub(crate) registration_hash: Option<String>,
    /// Snake-case proof type: eip712 or erc1271
    #[pyo3(get)]
    pub(crate) wallet_proof_type: Option<String>,
    #[pyo3(get)]
    pub(crate) wallet_proof: Option<String>,
    /// Chain id as a decimal string
    #[pyo3(get)]
    pub(crate) wallet_proof_chain_id: Option<String>,
    /// RFC3339 timestamp
    #[pyo3(get)]
    pub(crate) wallet_proof_deadline: Option<String>,
    #[pyo3(get)]
    pub(crate) active: bool,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::AgentIdentity> for AgentIdentity {
    fn from(i: stateset_core::AgentIdentity) -> Self {
        Self {
            id: i.id.to_string(),
            agent_registry: i.agent_registry,
            agent_id: i.agent_id,
            agent_uri: i.agent_uri,
            agent_wallet: i.agent_wallet,
            owner_address: i.owner_address,
            agent_card_id: i.agent_card_id.map(|id| id.to_string()),
            registration: i.registration,
            registration_hash: i.registration_hash,
            wallet_proof_type: i.wallet_proof_type.map(|t| t.to_string()),
            wallet_proof: i.wallet_proof,
            wallet_proof_chain_id: i.wallet_proof_chain_id.map(|c| c.to_string()),
            wallet_proof_deadline: i.wallet_proof_deadline.map(|d| d.to_rfc3339()),
            active: i.active,
            created_at: i.created_at.to_rfc3339(),
            updated_at: i.updated_at.to_rfc3339(),
        }
    }
}

/// A feedback entry about an agent.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct AgentFeedback {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) agent_registry: String,
    #[pyo3(get)]
    pub(crate) agent_id: String,
    #[pyo3(get)]
    pub(crate) client_address: String,
    /// Feedback index as a decimal string
    #[pyo3(get)]
    pub(crate) feedback_index: String,
    /// Signed integer value as a decimal string
    #[pyo3(get)]
    pub(crate) value: String,
    #[pyo3(get)]
    pub(crate) value_decimals: u32,
    #[pyo3(get)]
    pub(crate) tag1: Option<String>,
    #[pyo3(get)]
    pub(crate) tag2: Option<String>,
    #[pyo3(get)]
    pub(crate) endpoint: Option<String>,
    #[pyo3(get)]
    pub(crate) feedback_uri: Option<String>,
    #[pyo3(get)]
    pub(crate) feedback_hash: Option<String>,
    #[pyo3(get)]
    pub(crate) is_revoked: bool,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) revoked_at: Option<String>,
}

impl From<stateset_core::AgentFeedback> for AgentFeedback {
    fn from(f: stateset_core::AgentFeedback) -> Self {
        Self {
            id: f.id.to_string(),
            agent_registry: f.agent_registry,
            agent_id: f.agent_id,
            client_address: f.client_address,
            feedback_index: f.feedback_index.to_string(),
            value: f.value.to_string(),
            value_decimals: u32::from(f.value_decimals),
            tag1: f.tag1,
            tag2: f.tag2,
            endpoint: f.endpoint,
            feedback_uri: f.feedback_uri,
            feedback_hash: f.feedback_hash,
            is_revoked: f.is_revoked,
            created_at: f.created_at.to_rfc3339(),
            revoked_at: f.revoked_at.map(|d| d.to_rfc3339()),
        }
    }
}

/// Aggregate feedback summary for an agent.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct FeedbackSummary {
    /// Count as a decimal string
    #[pyo3(get)]
    pub(crate) count: String,
    /// Aggregate value as a decimal string
    #[pyo3(get)]
    pub(crate) summary_value: String,
    #[pyo3(get)]
    pub(crate) summary_value_decimals: u32,
}

impl From<stateset_core::FeedbackSummary> for FeedbackSummary {
    fn from(s: stateset_core::FeedbackSummary) -> Self {
        Self {
            count: s.count.to_string(),
            summary_value: s.summary_value.to_string(),
            summary_value_decimals: u32::from(s.summary_value_decimals),
        }
    }
}

/// A validation request submitted for an agent.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct AgentValidationRequest {
    #[pyo3(get)]
    pub(crate) request_hash: String,
    #[pyo3(get)]
    pub(crate) agent_registry: String,
    #[pyo3(get)]
    pub(crate) agent_id: String,
    #[pyo3(get)]
    pub(crate) validator_address: String,
    #[pyo3(get)]
    pub(crate) request_uri: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::AgentValidationRequest> for AgentValidationRequest {
    fn from(r: stateset_core::AgentValidationRequest) -> Self {
        Self {
            request_hash: r.request_hash,
            agent_registry: r.agent_registry,
            agent_id: r.agent_id,
            validator_address: r.validator_address,
            request_uri: r.request_uri,
            created_at: r.created_at.to_rfc3339(),
        }
    }
}

/// A validator's response to a validation request.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct AgentValidationResponse {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) request_hash: String,
    #[pyo3(get)]
    pub(crate) agent_registry: String,
    #[pyo3(get)]
    pub(crate) agent_id: String,
    #[pyo3(get)]
    pub(crate) validator_address: String,
    /// Validation score (0-100)
    #[pyo3(get)]
    pub(crate) response: u32,
    #[pyo3(get)]
    pub(crate) response_uri: Option<String>,
    #[pyo3(get)]
    pub(crate) response_hash: Option<String>,
    #[pyo3(get)]
    pub(crate) tag: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::AgentValidationResponse> for AgentValidationResponse {
    fn from(r: stateset_core::AgentValidationResponse) -> Self {
        Self {
            id: r.id.to_string(),
            request_hash: r.request_hash,
            agent_registry: r.agent_registry,
            agent_id: r.agent_id,
            validator_address: r.validator_address,
            response: u32::from(r.response),
            response_uri: r.response_uri,
            response_hash: r.response_hash,
            tag: r.tag,
            created_at: r.created_at.to_rfc3339(),
        }
    }
}

/// Current validation status for a request hash.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct AgentValidationStatus {
    #[pyo3(get)]
    pub(crate) validator_address: String,
    #[pyo3(get)]
    pub(crate) agent_registry: String,
    #[pyo3(get)]
    pub(crate) agent_id: String,
    #[pyo3(get)]
    pub(crate) response: u32,
    #[pyo3(get)]
    pub(crate) response_hash: Option<String>,
    #[pyo3(get)]
    pub(crate) tag: Option<String>,
    #[pyo3(get)]
    pub(crate) last_update: String,
}

impl From<stateset_core::AgentValidationStatus> for AgentValidationStatus {
    fn from(s: stateset_core::AgentValidationStatus) -> Self {
        Self {
            validator_address: s.validator_address,
            agent_registry: s.agent_registry,
            agent_id: s.agent_id,
            response: u32::from(s.response),
            response_hash: s.response_hash,
            tag: s.tag,
            last_update: s.last_update.to_rfc3339(),
        }
    }
}

/// Aggregate validation summary for an agent.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ValidationSummary {
    /// Count as a decimal string
    #[pyo3(get)]
    pub(crate) count: String,
    #[pyo3(get)]
    pub(crate) average_response: u32,
}

impl From<stateset_core::ValidationSummary> for ValidationSummary {
    fn from(s: stateset_core::ValidationSummary) -> Self {
        Self { count: s.count.to_string(), average_response: u32::from(s.average_response) }
    }
}

/// A response appended to an existing agent feedback entry.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct AgentFeedbackResponse {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) agent_registry: String,
    #[pyo3(get)]
    pub(crate) agent_id: String,
    #[pyo3(get)]
    pub(crate) client_address: String,
    /// Feedback index as a decimal string
    #[pyo3(get)]
    pub(crate) feedback_index: String,
    #[pyo3(get)]
    pub(crate) responder_address: String,
    #[pyo3(get)]
    pub(crate) response_uri: String,
    #[pyo3(get)]
    pub(crate) response_hash: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::AgentFeedbackResponse> for AgentFeedbackResponse {
    fn from(r: stateset_core::AgentFeedbackResponse) -> Self {
        Self {
            id: r.id.to_string(),
            agent_registry: r.agent_registry,
            agent_id: r.agent_id,
            client_address: r.client_address,
            feedback_index: r.feedback_index.to_string(),
            responder_address: r.responder_address,
            response_uri: r.response_uri,
            response_hash: r.response_hash,
            created_at: r.created_at.to_rfc3339(),
        }
    }
}

/// ERC-8004 trustless agent registries: identity, reputation and validation.
///
/// Large integers (chain ids, feedback indexes, counts, signed feedback values)
/// cross as exact decimal strings; timestamps as RFC3339 strings; enums as
/// snake_case strings.
#[pyclass]
pub struct Erc8004 {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Erc8004 {
    // ---- Identity registry ----

    /// Register a new agent identity.
    ///
    /// `wallet_proof_type` is eip712 or erc1271.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        agent_registry,
        agent_id,
        agent_uri,
        agent_wallet=None,
        owner_address=None,
        agent_card_id=None,
        registration=None,
        registration_hash=None,
        wallet_proof_type=None,
        wallet_proof=None,
        wallet_proof_chain_id=None,
        wallet_proof_deadline=None,
        active=None,
    ))]
    fn register_identity(
        &self,
        agent_registry: String,
        agent_id: String,
        agent_uri: String,
        agent_wallet: Option<String>,
        owner_address: Option<String>,
        agent_card_id: Option<String>,
        registration: Option<String>,
        registration_hash: Option<String>,
        wallet_proof_type: Option<String>,
        wallet_proof: Option<String>,
        wallet_proof_chain_id: Option<String>,
        wallet_proof_deadline: Option<String>,
        active: Option<bool>,
    ) -> PyResult<AgentIdentity> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let identity = commerce
            .erc8004()
            .register_identity(stateset_core::CreateAgentIdentity {
                agent_registry,
                agent_id,
                agent_uri,
                agent_wallet,
                owner_address,
                agent_card_id: parse_optional_uuid_py(agent_card_id, "agent_card_id")?,
                registration,
                registration_hash,
                wallet_proof_type: wallet_proof_type
                    .as_deref()
                    .map(parse_wallet_proof_type_py)
                    .transpose()?,
                wallet_proof,
                wallet_proof_chain_id: wallet_proof_chain_id
                    .as_deref()
                    .map(|c| parse_u64_py(c, "wallet_proof_chain_id"))
                    .transpose()?,
                wallet_proof_deadline: parse_rfc3339_opt_py(
                    wallet_proof_deadline,
                    "wallet_proof_deadline",
                )?,
                active,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to register agent identity: {}", e))
            })?;
        Ok(identity.into())
    }

    /// Get an agent identity by registry and agent id.
    fn get_identity(
        &self,
        agent_registry: String,
        agent_id: String,
    ) -> PyResult<Option<AgentIdentity>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let identity = commerce
            .erc8004()
            .get_identity(&agent_registry, &agent_id)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get agent identity: {}", e)))?;
        Ok(identity.map(Into::into))
    }

    /// Get an agent identity by its bound wallet address.
    fn get_identity_by_wallet(&self, agent_wallet: String) -> PyResult<Option<AgentIdentity>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let identity = commerce.erc8004().get_identity_by_wallet(&agent_wallet).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get agent identity by wallet: {}", e))
        })?;
        Ok(identity.map(Into::into))
    }

    /// Update an agent identity.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        agent_registry,
        agent_id,
        agent_uri=None,
        agent_wallet=None,
        owner_address=None,
        agent_card_id=None,
        registration=None,
        registration_hash=None,
        wallet_proof_type=None,
        wallet_proof=None,
        wallet_proof_chain_id=None,
        wallet_proof_deadline=None,
        active=None,
    ))]
    fn update_identity(
        &self,
        agent_registry: String,
        agent_id: String,
        agent_uri: Option<String>,
        agent_wallet: Option<String>,
        owner_address: Option<String>,
        agent_card_id: Option<String>,
        registration: Option<String>,
        registration_hash: Option<String>,
        wallet_proof_type: Option<String>,
        wallet_proof: Option<String>,
        wallet_proof_chain_id: Option<String>,
        wallet_proof_deadline: Option<String>,
        active: Option<bool>,
    ) -> PyResult<AgentIdentity> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let identity = commerce
            .erc8004()
            .update_identity(
                &agent_registry,
                &agent_id,
                stateset_core::UpdateAgentIdentity {
                    agent_uri,
                    agent_wallet,
                    owner_address,
                    agent_card_id: parse_optional_uuid_py(agent_card_id, "agent_card_id")?,
                    registration,
                    registration_hash,
                    wallet_proof_type: wallet_proof_type
                        .as_deref()
                        .map(parse_wallet_proof_type_py)
                        .transpose()?,
                    wallet_proof,
                    wallet_proof_chain_id: wallet_proof_chain_id
                        .as_deref()
                        .map(|c| parse_u64_py(c, "wallet_proof_chain_id"))
                        .transpose()?,
                    wallet_proof_deadline: parse_rfc3339_opt_py(
                        wallet_proof_deadline,
                        "wallet_proof_deadline",
                    )?,
                    active,
                },
            )
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to update agent identity: {}", e))
            })?;
        Ok(identity.into())
    }

    /// Bind a wallet to an agent identity, with optional on-chain proof data.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        agent_registry,
        agent_id,
        agent_wallet,
        proof_type=None,
        proof=None,
        proof_chain_id=None,
        proof_deadline=None,
    ))]
    fn set_agent_wallet(
        &self,
        agent_registry: String,
        agent_id: String,
        agent_wallet: String,
        proof_type: Option<String>,
        proof: Option<String>,
        proof_chain_id: Option<String>,
        proof_deadline: Option<String>,
    ) -> PyResult<AgentIdentity> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let identity = commerce
            .erc8004()
            .set_agent_wallet(
                &agent_registry,
                &agent_id,
                &agent_wallet,
                proof_type.as_deref().map(parse_wallet_proof_type_py).transpose()?,
                proof.as_deref(),
                proof_chain_id.as_deref().map(|c| parse_u64_py(c, "proof_chain_id")).transpose()?,
                parse_rfc3339_opt_py(proof_deadline, "proof_deadline")?,
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to set agent wallet: {}", e)))?;
        Ok(identity.into())
    }

    /// Clear the wallet binding on an agent identity.
    fn clear_agent_wallet(
        &self,
        agent_registry: String,
        agent_id: String,
    ) -> PyResult<AgentIdentity> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let identity = commerce
            .erc8004()
            .clear_agent_wallet(&agent_registry, &agent_id)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to clear agent wallet: {}", e)))?;
        Ok(identity.into())
    }

    /// List agent identities matching the filter.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        agent_registry=None,
        agent_id=None,
        agent_wallet=None,
        owner_address=None,
        agent_card_id=None,
        active=None,
        limit=None,
        offset=None,
    ))]
    fn list_identities(
        &self,
        agent_registry: Option<String>,
        agent_id: Option<String>,
        agent_wallet: Option<String>,
        owner_address: Option<String>,
        agent_card_id: Option<String>,
        active: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<AgentIdentity>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::AgentIdentityFilter {
            agent_registry,
            agent_id,
            agent_wallet,
            owner_address,
            agent_card_id: parse_optional_uuid_py(agent_card_id, "agent_card_id")?,
            active,
            limit,
            offset,
        };
        let identities = commerce.erc8004().list_identities(filter).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list agent identities: {}", e))
        })?;
        Ok(identities.into_iter().map(Into::into).collect())
    }

    /// Count identities matching a filter (returned as a decimal string).
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        agent_registry=None,
        agent_id=None,
        agent_wallet=None,
        owner_address=None,
        agent_card_id=None,
        active=None,
        limit=None,
        offset=None,
    ))]
    fn count_identities(
        &self,
        agent_registry: Option<String>,
        agent_id: Option<String>,
        agent_wallet: Option<String>,
        owner_address: Option<String>,
        agent_card_id: Option<String>,
        active: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<String> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::AgentIdentityFilter {
            agent_registry,
            agent_id,
            agent_wallet,
            owner_address,
            agent_card_id: parse_optional_uuid_py(agent_card_id, "agent_card_id")?,
            active,
            limit,
            offset,
        };
        let count = commerce.erc8004().count_identities(filter).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to count agent identities: {}", e))
        })?;
        Ok(count.to_string())
    }

    // ---- Reputation registry ----

    /// Give feedback about an agent.
    ///
    /// `value` is a signed integer decimal string scaled by `value_decimals`.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        agent_registry,
        agent_id,
        client_address,
        value,
        value_decimals,
        tag1=None,
        tag2=None,
        endpoint=None,
        feedback_uri=None,
        feedback_hash=None,
    ))]
    fn give_feedback(
        &self,
        agent_registry: String,
        agent_id: String,
        client_address: String,
        value: String,
        value_decimals: u32,
        tag1: Option<String>,
        tag2: Option<String>,
        endpoint: Option<String>,
        feedback_uri: Option<String>,
        feedback_hash: Option<String>,
    ) -> PyResult<AgentFeedback> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let feedback = commerce
            .erc8004()
            .give_feedback(stateset_core::CreateAgentFeedback {
                agent_registry,
                agent_id,
                client_address,
                value: parse_i128_py(&value, "value")?,
                value_decimals: parse_u8_py(value_decimals, "value_decimals")?,
                tag1,
                tag2,
                endpoint,
                feedback_uri,
                feedback_hash,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to give agent feedback: {}", e))
            })?;
        Ok(feedback.into())
    }

    /// Revoke a previously given feedback entry.
    fn revoke_feedback(
        &self,
        agent_registry: String,
        agent_id: String,
        client_address: String,
        feedback_index: String,
    ) -> PyResult<AgentFeedback> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let feedback = commerce
            .erc8004()
            .revoke_feedback(
                &agent_registry,
                &agent_id,
                &client_address,
                parse_u64_py(&feedback_index, "feedback_index")?,
            )
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to revoke agent feedback: {}", e))
            })?;
        Ok(feedback.into())
    }

    /// Read a single feedback entry.
    fn read_feedback(
        &self,
        agent_registry: String,
        agent_id: String,
        client_address: String,
        feedback_index: String,
    ) -> PyResult<Option<AgentFeedback>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let feedback = commerce
            .erc8004()
            .read_feedback(
                &agent_registry,
                &agent_id,
                &client_address,
                parse_u64_py(&feedback_index, "feedback_index")?,
            )
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to read agent feedback: {}", e))
            })?;
        Ok(feedback.map(Into::into))
    }

    /// Read all feedback entries matching the filter.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        agent_registry=None,
        agent_id=None,
        client_addresses=None,
        tag1=None,
        tag2=None,
        include_revoked=None,
        limit=None,
        offset=None,
    ))]
    fn read_all_feedback(
        &self,
        agent_registry: Option<String>,
        agent_id: Option<String>,
        client_addresses: Option<Vec<String>>,
        tag1: Option<String>,
        tag2: Option<String>,
        include_revoked: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<AgentFeedback>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::AgentFeedbackFilter {
            agent_registry,
            agent_id,
            client_addresses,
            tag1,
            tag2,
            include_revoked,
            limit,
            offset,
        };
        let feedback = commerce.erc8004().read_all_feedback(filter).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to read agent feedback: {}", e))
        })?;
        Ok(feedback.into_iter().map(Into::into).collect())
    }

    /// Aggregate feedback summary for an agent.
    #[pyo3(signature = (agent_registry, agent_id, client_addresses=None, tag1=None, tag2=None))]
    fn feedback_summary(
        &self,
        agent_registry: String,
        agent_id: String,
        client_addresses: Option<Vec<String>>,
        tag1: Option<String>,
        tag2: Option<String>,
    ) -> PyResult<FeedbackSummary> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let summary = commerce
            .erc8004()
            .feedback_summary(
                &agent_registry,
                &agent_id,
                client_addresses.unwrap_or_default(),
                tag1,
                tag2,
            )
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to get feedback summary: {}", e))
            })?;
        Ok(summary.into())
    }

    // ---- Validation registry ----

    /// Submit a validation request for an agent.
    fn request_validation(
        &self,
        request_hash: String,
        agent_registry: String,
        agent_id: String,
        validator_address: String,
        request_uri: String,
    ) -> PyResult<AgentValidationRequest> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let request = commerce
            .erc8004()
            .request_validation(stateset_core::CreateAgentValidationRequest {
                request_hash,
                agent_registry,
                agent_id,
                validator_address,
                request_uri,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to request validation: {}", e)))?;
        Ok(request.into())
    }

    /// Record a validator's response to a validation request.
    ///
    /// `response` is a validation score in the range 0-100.
    #[pyo3(signature = (request_hash, response, response_uri=None, response_hash=None, tag=None))]
    fn respond_validation(
        &self,
        request_hash: String,
        response: u32,
        response_uri: Option<String>,
        response_hash: Option<String>,
        tag: Option<String>,
    ) -> PyResult<AgentValidationResponse> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let response = commerce
            .erc8004()
            .respond_validation(
                &request_hash,
                stateset_core::CreateAgentValidationResponse {
                    response: parse_u8_py(response, "response")?,
                    response_uri,
                    response_hash,
                    tag,
                },
            )
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to respond to validation: {}", e))
            })?;
        Ok(response.into())
    }

    /// Current validation status for a request hash.
    fn validation_status(&self, request_hash: String) -> PyResult<Option<AgentValidationStatus>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let status = commerce.erc8004().validation_status(&request_hash).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get validation status: {}", e))
        })?;
        Ok(status.map(Into::into))
    }

    /// Aggregate validation summary for an agent.
    #[pyo3(signature = (agent_registry, agent_id, validator_addresses=None, tag=None))]
    fn validation_summary(
        &self,
        agent_registry: String,
        agent_id: String,
        validator_addresses: Option<Vec<String>>,
        tag: Option<String>,
    ) -> PyResult<ValidationSummary> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let summary = commerce
            .erc8004()
            .validation_summary(&agent_registry, &agent_id, validator_addresses, tag)
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to get validation summary: {}", e))
            })?;
        Ok(summary.into())
    }

    /// Set or update an agent identity metadata entry (raw bytes).
    fn set_identity_metadata(
        &self,
        agent_registry: String,
        agent_id: String,
        metadata_key: String,
        metadata_value: Vec<u8>,
    ) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        commerce
            .erc8004()
            .set_identity_metadata(
                &agent_registry,
                &agent_id,
                stateset_core::AgentMetadataEntry { metadata_key, metadata_value },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to set identity metadata: {}", e)))
    }

    /// Get an agent identity metadata value by key as bytes, or None.
    fn get_identity_metadata<'py>(
        &self,
        py: Python<'py>,
        agent_registry: String,
        agent_id: String,
        metadata_key: String,
    ) -> PyResult<Option<Bound<'py, pyo3::types::PyBytes>>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let value = commerce
            .erc8004()
            .get_identity_metadata(&agent_registry, &agent_id, &metadata_key)
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to get identity metadata: {}", e))
            })?;
        Ok(value.map(|bytes| pyo3::types::PyBytes::new(py, &bytes)))
    }

    /// Delete an agent identity metadata entry.
    fn delete_identity_metadata(
        &self,
        agent_registry: String,
        agent_id: String,
        metadata_key: String,
    ) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        commerce
            .erc8004()
            .delete_identity_metadata(&agent_registry, &agent_id, &metadata_key)
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to delete identity metadata: {}", e))
            })
    }

    /// Append a response to an existing feedback entry.
    #[pyo3(signature = (
        agent_registry,
        agent_id,
        client_address,
        feedback_index,
        responder_address,
        response_uri,
        response_hash=None,
    ))]
    fn append_feedback_response(
        &self,
        agent_registry: String,
        agent_id: String,
        client_address: String,
        feedback_index: String,
        responder_address: String,
        response_uri: String,
        response_hash: Option<String>,
    ) -> PyResult<AgentFeedbackResponse> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let response = commerce
            .erc8004()
            .append_feedback_response(stateset_core::CreateAgentFeedbackResponse {
                agent_registry,
                agent_id,
                client_address,
                feedback_index: parse_u64_py(&feedback_index, "feedback_index")?,
                responder_address,
                response_uri,
                response_hash,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to append feedback response: {}", e))
            })?;
        Ok(response.into())
    }

    /// Count responses to a feedback entry (returned as decimal string).
    #[pyo3(signature = (agent_registry, agent_id, client_address, feedback_index, responders=None))]
    fn feedback_response_count(
        &self,
        agent_registry: String,
        agent_id: String,
        client_address: String,
        feedback_index: String,
        responders: Option<Vec<String>>,
    ) -> PyResult<String> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let idx = parse_u64_py(&feedback_index, "feedback_index")?;
        let count = commerce
            .erc8004()
            .feedback_response_count(&agent_registry, &agent_id, &client_address, idx, responders)
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to count feedback responses: {}", e))
            })?;
        Ok(count.to_string())
    }

    /// List distinct client addresses that have left feedback for an agent.
    fn feedback_clients(&self, agent_registry: String, agent_id: String) -> PyResult<Vec<String>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        commerce
            .erc8004()
            .feedback_clients(&agent_registry, &agent_id)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list feedback clients: {}", e)))
    }

    /// Get the last feedback index submitted by a client for an agent (decimal string).
    fn last_feedback_index(
        &self,
        agent_registry: String,
        agent_id: String,
        client_address: String,
    ) -> PyResult<String> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let idx = commerce
            .erc8004()
            .last_feedback_index(&agent_registry, &agent_id, &client_address)
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to get last feedback index: {}", e))
            })?;
        Ok(idx.to_string())
    }

    /// List validation request hashes associated with an agent.
    fn agent_validations(&self, agent_registry: String, agent_id: String) -> PyResult<Vec<String>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        commerce.erc8004().agent_validations(&agent_registry, &agent_id).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list agent validations: {}", e))
        })
    }

    /// List validation request hashes assigned to a validator address.
    fn validator_requests(&self, validator_address: String) -> PyResult<Vec<String>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        commerce.erc8004().validator_requests(&validator_address).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list validator requests: {}", e))
        })
    }
}
