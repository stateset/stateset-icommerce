use super::Commerce;
use stateset_core::{
    CommerceError, ExecutionReceipt, HostEffectBegin, HostEffectFinish, KernelPolicy, Result,
};
use stateset_db::kernel::host_effect::{
    HostReceipt, IntentCommand, KernelHostEffects, ReconcileCommand,
};
use uuid::Uuid;

impl Commerce {
    fn host_effects(&self, policy: KernelPolicy) -> Result<Box<dyn KernelHostEffects>> {
        self.db.kernel_host_effects(policy).ok_or_else(|| {
            CommerceError::NotPermitted(format!(
                "The {} backend does not provide durable host-effect claims",
                self.db.backend_name()
            ))
        })
    }

    /// Authorize and claim a typed external effect. Only a fresh apply can receive a dispatch token.
    pub fn begin_kernel_host_effect(
        &self,
        command: &IntentCommand,
        policy: KernelPolicy,
    ) -> Result<HostEffectBegin> {
        self.host_effects(policy)?.begin(command)
    }

    /// Seal evidence obtained by the worker holding the original dispatch token.
    pub fn finish_kernel_host_effect(
        &self,
        command: &IntentCommand,
        policy: KernelPolicy,
        confirmation: &HostEffectFinish,
    ) -> Result<HostReceipt> {
        self.host_effects(policy)?.finish(command, confirmation)
    }

    /// Record independently verified operator evidence after an ambiguous host outcome.
    pub fn reconcile_kernel_host_effect(
        &self,
        command: &ReconcileCommand,
        policy: KernelPolicy,
    ) -> Result<ExecutionReceipt<Uuid>> {
        self.host_effects(policy)?.reconcile(command)
    }
}
