//! A host effect crosses the database transaction boundary. Receipts retain
//! the authorized public terms and evidence of its outcome. Only the host
//! receiving the first dispatch claim may perform the external operation.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::ExecutionReceipt;

/// Policy-visible terms of an external operation. The digest also covers
/// private arguments which cannot be copied into a receipt or approval log.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostEffectIntent {
    pub args_digest: String,
    pub context_digest: String,
    pub effect: Map<String, Value>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostEffectOutcome {
    Confirmed,
    Failed,
    Unknown,
}

/// Redacted outcome evidence supplied by the configured host driver.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostEffectEvidence {
    pub outcome: HostEffectOutcome,
    pub result_digest: String,
    pub summary: Map<String, Value>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct HostEffectRecord {
    pub intent: HostEffectIntent,
    /// Only the verifier is durable. It cannot be used to exercise the claim.
    pub claim_hash: String,
    pub evidence: Option<HostEffectEvidence>,
}

/// A claim token is returned once across all callers and replicas. Never
/// include this structure in tool results or application logs.
#[derive(Serialize)]
pub struct HostEffectBegin {
    pub receipt: ExecutionReceipt<HostEffectRecord>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claim_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostEffectFinish {
    pub claim_token: String,
    pub evidence: HostEffectEvidence,
}

// Both values may appear in an integrating application's debug logs. Never
// format a live dispatch token, even when an assertion or worker fails.
impl std::fmt::Debug for HostEffectBegin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostEffectBegin")
            .field("receipt", &self.receipt)
            .field("claimed", &self.claim_token.is_some())
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for HostEffectFinish {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostEffectFinish").field("evidence", &self.evidence).finish_non_exhaustive()
    }
}

/// An operator can confirm the outcome after a lost dispatch acknowledgement.
/// Binding the last receipt protects a late provider response racing recovery.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReconcileHostEffect {
    pub original_idempotency_key: String,
    pub expected_receipt_id: Uuid,
    pub evidence: HostEffectEvidence,
}

/// The finite set of provider and host operations in this engine build.
/// Keep the catalog inside the crate so standalone crates.io builds use the
/// same authority boundary as the CLI.
pub fn kernel_host_commands() -> &'static [String] {
    static COMMANDS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    COMMANDS
        .get_or_init(|| {
            serde_json::from_str(include_str!("host_effect_commands.json"))
                .expect("built-in host-effect command catalog")
        })
        .as_slice()
}

/// Whether this tool's name identifies a supported host command.
pub fn is_kernel_host_command(command: &str) -> bool {
    kernel_host_commands().binary_search_by(|known| known.as_str().cmp(command)).is_ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_host_command_is_uniquely_named_and_individually_addressable() {
        let commands = super::kernel_host_commands();
        assert!(!commands.is_empty());
        assert!(commands.windows(2).all(|pair| pair[0] < pair[1]));
        for command in commands {
            assert!(command.starts_with("host."));
            assert!(super::is_kernel_host_command(command));
        }
        assert!(!super::is_kernel_host_command("host.execute_arbitrary"));
    }
}
