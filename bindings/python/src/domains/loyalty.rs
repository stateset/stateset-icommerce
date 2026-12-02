#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Loyalty  (points are integers; reward `value` is an exact decimal string)
// ============================================================================

#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct LoyaltyTierInput {
    #[pyo3(get, set)]
    pub(crate) name: String,
    #[pyo3(get, set)]
    pub(crate) min_points: i64,
    #[pyo3(get, set)]
    pub(crate) multiplier: f64,
    #[pyo3(get, set)]
    pub(crate) perks: Vec<String>,
}

#[pymethods]
impl LoyaltyTierInput {
    #[new]
    #[pyo3(signature = (name, min_points=0, multiplier=1.0, perks=Vec::new()))]
    fn new(name: String, min_points: i64, multiplier: f64, perks: Vec<String>) -> Self {
        Self { name, min_points, multiplier, perks }
    }
}

// Output-only; Clone is needed for the nested `tiers` getter on
// LoyaltyProgram, but this type is never extracted from Python.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct LoyaltyTier {
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) min_points: i64,
    #[pyo3(get)]
    pub(crate) multiplier: f64,
    #[pyo3(get)]
    pub(crate) perks: Vec<String>,
}

impl From<stateset_core::LoyaltyTier> for LoyaltyTier {
    fn from(t: stateset_core::LoyaltyTier) -> Self {
        Self {
            name: t.name,
            min_points: t.min_points as i64,
            multiplier: t.multiplier,
            perks: t.perks,
        }
    }
}

#[pyclass]
pub struct LoyaltyProgram {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) description: Option<String>,
    #[pyo3(get)]
    pub(crate) points_per_dollar: u32,
    #[pyo3(get)]
    pub(crate) tiers: Vec<LoyaltyTier>,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::LoyaltyProgram> for LoyaltyProgram {
    fn from(p: stateset_core::LoyaltyProgram) -> Self {
        Self {
            id: p.id.to_string(),
            name: p.name,
            description: p.description,
            points_per_dollar: p.points_per_dollar,
            tiers: p.tiers.into_iter().map(Into::into).collect(),
            status: format!("{}", p.status),
            created_at: p.created_at.to_rfc3339(),
            updated_at: p.updated_at.to_rfc3339(),
        }
    }
}

#[pyclass]
pub struct LoyaltyAccount {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) program_id: String,
    #[pyo3(get)]
    pub(crate) points_balance: i64,
    #[pyo3(get)]
    pub(crate) lifetime_points: i64,
    #[pyo3(get)]
    pub(crate) tier: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::LoyaltyAccount> for LoyaltyAccount {
    fn from(a: stateset_core::LoyaltyAccount) -> Self {
        Self {
            id: a.id.to_string(),
            customer_id: a.customer_id.to_string(),
            program_id: a.program_id.to_string(),
            points_balance: a.points_balance,
            lifetime_points: a.lifetime_points as i64,
            tier: a.tier,
            created_at: a.created_at.to_rfc3339(),
            updated_at: a.updated_at.to_rfc3339(),
        }
    }
}

#[pyclass]
pub struct LoyaltyTransaction {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) account_id: String,
    #[pyo3(get)]
    pub(crate) points: i64,
    #[pyo3(get)]
    pub(crate) transaction_type: String,
    #[pyo3(get)]
    pub(crate) reference_id: Option<String>,
    #[pyo3(get)]
    pub(crate) description: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::LoyaltyTransaction> for LoyaltyTransaction {
    fn from(t: stateset_core::LoyaltyTransaction) -> Self {
        Self {
            id: t.id.to_string(),
            account_id: t.account_id.to_string(),
            points: t.points,
            transaction_type: format!("{}", t.transaction_type),
            reference_id: t.reference_id,
            description: t.description,
            created_at: t.created_at.to_rfc3339(),
        }
    }
}

#[pyclass]
pub struct Reward {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) program_id: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) description: Option<String>,
    #[pyo3(get)]
    pub(crate) points_cost: i64,
    #[pyo3(get)]
    pub(crate) reward_type: String,
    /// Exact decimal string, if set
    #[pyo3(get)]
    pub(crate) value: Option<String>,
    #[pyo3(get)]
    pub(crate) is_active: bool,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::Reward> for Reward {
    fn from(r: stateset_core::Reward) -> Self {
        Self {
            id: r.id.to_string(),
            program_id: r.program_id.to_string(),
            name: r.name,
            description: r.description,
            points_cost: r.points_cost as i64,
            reward_type: format!("{}", r.reward_type),
            value: r.value.map(|v| v.to_string()),
            is_active: r.is_active,
            created_at: r.created_at.to_rfc3339(),
            updated_at: r.updated_at.to_rfc3339(),
        }
    }
}

#[pyclass]
pub struct Loyalty {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Loyalty {
    /// Whether the loyalty backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.loyalty().is_supported())
    }

    /// Create a loyalty program. `tiers` is a list of LoyaltyTierInput.
    #[pyo3(signature = (name, points_per_dollar, description=None, tiers=Vec::new()))]
    fn create_program(
        &self,
        name: String,
        points_per_dollar: u32,
        description: Option<String>,
        tiers: Vec<LoyaltyTierInput>,
    ) -> PyResult<LoyaltyProgram> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let tiers = tiers
            .into_iter()
            .map(|t| stateset_core::LoyaltyTier {
                name: t.name,
                min_points: t.min_points.max(0) as u64,
                multiplier: t.multiplier,
                perks: t.perks,
            })
            .collect();
        let program = commerce
            .loyalty()
            .create_program(stateset_core::CreateLoyaltyProgram {
                name,
                description,
                points_per_dollar,
                tiers,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create program: {}", e)))?;
        Ok(program.into())
    }

    fn get_program(&self, id: String) -> PyResult<Option<LoyaltyProgram>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let program = commerce
            .loyalty()
            .get_program(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get program: {}", e)))?;
        Ok(program.map(Into::into))
    }

    fn list_programs(&self) -> PyResult<Vec<LoyaltyProgram>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let programs = commerce
            .loyalty()
            .list_programs()
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list programs: {}", e)))?;
        Ok(programs.into_iter().map(Into::into).collect())
    }

    /// Enroll a customer in a loyalty program.
    fn enroll(&self, customer_id: String, program_id: String) -> PyResult<LoyaltyAccount> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let customer_id: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let program_id: uuid::Uuid =
            program_id.parse().map_err(|_| PyValueError::new_err("Invalid program UUID"))?;
        let account = commerce
            .loyalty()
            .enroll(stateset_core::EnrollCustomer {
                customer_id: customer_id.into(),
                program_id: program_id.into(),
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to enroll: {}", e)))?;
        Ok(account.into())
    }

    fn get_account(&self, id: String) -> PyResult<Option<LoyaltyAccount>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let account = commerce
            .loyalty()
            .get_account(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get account: {}", e)))?;
        Ok(account.map(Into::into))
    }

    /// Adjust an account's points. `transaction_type` is e.g. "earn", "redeem".
    #[pyo3(signature = (account_id, points, transaction_type, reference_id=None, description=None))]
    fn adjust_points(
        &self,
        account_id: String,
        points: i64,
        transaction_type: String,
        reference_id: Option<String>,
        description: Option<String>,
    ) -> PyResult<LoyaltyTransaction> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let account_id: uuid::Uuid =
            account_id.parse().map_err(|_| PyValueError::new_err("Invalid account UUID"))?;
        let transaction_type = transaction_type
            .parse::<stateset_core::LoyaltyTransactionType>()
            .map_err(|_| PyValueError::new_err("Invalid transaction_type"))?;
        let txn = commerce
            .loyalty()
            .adjust_points(stateset_core::AdjustPoints {
                account_id: account_id.into(),
                points,
                transaction_type,
                reference_id,
                description,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to adjust points: {}", e)))?;
        Ok(txn.into())
    }

    #[pyo3(signature = (account_id, limit=None))]
    fn get_transactions(
        &self,
        account_id: String,
        limit: Option<u32>,
    ) -> PyResult<Vec<LoyaltyTransaction>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            account_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let txns = commerce
            .loyalty()
            .get_transactions(uuid.into(), limit)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get transactions: {}", e)))?;
        Ok(txns.into_iter().map(Into::into).collect())
    }

    /// Create a reward. `value` is an exact decimal string (optional).
    #[pyo3(signature = (program_id, name, points_cost, reward_type, description=None, value=None))]
    fn create_reward(
        &self,
        program_id: String,
        name: String,
        points_cost: i64,
        reward_type: String,
        description: Option<String>,
        value: Option<String>,
    ) -> PyResult<Reward> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let program_id: uuid::Uuid =
            program_id.parse().map_err(|_| PyValueError::new_err("Invalid program UUID"))?;
        let reward_type = reward_type
            .parse::<stateset_core::RewardType>()
            .map_err(|_| PyValueError::new_err("Invalid reward_type"))?;
        let value = match value.as_deref() {
            Some(s) => Some(
                s.parse::<Decimal>().map_err(|_| PyValueError::new_err("Invalid value decimal"))?,
            ),
            None => None,
        };
        let reward = commerce
            .loyalty()
            .create_reward(stateset_core::CreateReward {
                program_id: program_id.into(),
                name,
                description,
                points_cost: points_cost.max(0) as u64,
                reward_type,
                value,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create reward: {}", e)))?;
        Ok(reward.into())
    }

    fn get_reward(&self, id: String) -> PyResult<Option<Reward>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let reward = commerce
            .loyalty()
            .get_reward(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get reward: {}", e)))?;
        Ok(reward.map(Into::into))
    }

    fn delete_reward(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        commerce
            .loyalty()
            .delete_reward(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete reward: {}", e)))?;
        Ok(())
    }

    fn get_account_by_customer(
        &self,
        customer_id: String,
        program_id: String,
    ) -> PyResult<Option<LoyaltyAccount>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let customer_id: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let program_id: uuid::Uuid =
            program_id.parse().map_err(|_| PyValueError::new_err("Invalid program UUID"))?;
        let account = commerce
            .loyalty()
            .get_account_by_customer(customer_id.into(), program_id.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get account: {}", e)))?;
        Ok(account.map(Into::into))
    }

    #[pyo3(signature = (customer_id=None, program_id=None, tier=None, limit=None, offset=None))]
    fn list_accounts(
        &self,
        customer_id: Option<String>,
        program_id: Option<String>,
        tier: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<LoyaltyAccount>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let customer_id = match customer_id.as_deref() {
            Some(s) => Some(
                s.parse::<uuid::Uuid>()
                    .map_err(|_| PyValueError::new_err("Invalid customer UUID"))?
                    .into(),
            ),
            None => None,
        };
        let program_id = match program_id.as_deref() {
            Some(s) => Some(
                s.parse::<uuid::Uuid>()
                    .map_err(|_| PyValueError::new_err("Invalid program UUID"))?
                    .into(),
            ),
            None => None,
        };
        let accounts = commerce
            .loyalty()
            .list_accounts(stateset_core::LoyaltyAccountFilter {
                customer_id,
                program_id,
                tier,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list accounts: {}", e)))?;
        Ok(accounts.into_iter().map(Into::into).collect())
    }

    #[pyo3(signature = (program_id=None, reward_type=None, is_active=None, limit=None, offset=None))]
    fn list_rewards(
        &self,
        program_id: Option<String>,
        reward_type: Option<String>,
        is_active: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<Reward>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let program_id = match program_id.as_deref() {
            Some(s) => Some(
                s.parse::<uuid::Uuid>()
                    .map_err(|_| PyValueError::new_err("Invalid program UUID"))?
                    .into(),
            ),
            None => None,
        };
        let reward_type = match reward_type.as_deref() {
            Some(s) => Some(
                s.parse::<stateset_core::RewardType>()
                    .map_err(|_| PyValueError::new_err("Invalid reward_type"))?,
            ),
            None => None,
        };
        let rewards = commerce
            .loyalty()
            .list_rewards(stateset_core::RewardFilter {
                program_id,
                reward_type,
                is_active,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list rewards: {}", e)))?;
        Ok(rewards.into_iter().map(Into::into).collect())
    }
}
