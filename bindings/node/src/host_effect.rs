use super::{ErrCode, Handle, guard, wrap};
use napi::{Env, JsUnknown, Task, bindgen_prelude::*};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use stateset_core::KernelPolicy;

enum Action {
    Begin,
    Finish(Value),
    Reconcile,
}

/// Runs on a libuv worker so a synchronous PostgreSQL backend can use its
/// own live runtime without blocking the JavaScript event loop.
pub struct HostEffectTask {
    commerce: Handle,
    command: Value,
    policy: Value,
    action: Action,
}

impl HostEffectTask {
    pub(super) fn begin(commerce: Handle, command: Value, policy: Value) -> Self {
        Self { commerce, command, policy, action: Action::Begin }
    }
    pub(super) fn finish(
        commerce: Handle,
        command: Value,
        policy: Value,
        confirmation: Value,
    ) -> Self {
        Self { commerce, command, policy, action: Action::Finish(confirmation) }
    }
    pub(super) fn reconcile(commerce: Handle, command: Value, policy: Value) -> Self {
        Self { commerce, command, policy, action: Action::Reconcile }
    }
}

fn decode<T: DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value)
        .map_err(|e| wrap(ErrCode::Validation, "Invalid host effect command", e))
}

fn encode<T: Serialize>(result: stateset_core::Result<T>) -> Result<Value> {
    let result = result.map_err(|e| wrap(ErrCode::Internal, "Kernel host effect failed", e))?;
    serde_json::to_value(result)
        .map_err(|e| wrap(ErrCode::Internal, "Failed to encode host effect receipt", e))
}

impl Task for HostEffectTask {
    type Output = Value;
    type JsValue = JsUnknown;
    fn compute(&mut self) -> Result<Value> {
        guard(|| {
            let commerce = self.commerce.get()?;
            let policy: KernelPolicy = decode(self.policy.take())?;
            let command = self.command.take();
            match &mut self.action {
                Action::Begin => {
                    encode(commerce.begin_kernel_host_effect(&decode(command)?, policy))
                }
                Action::Finish(confirmation) => encode(commerce.finish_kernel_host_effect(
                    &decode(command)?,
                    policy,
                    &decode(confirmation.take())?,
                )),
                Action::Reconcile => {
                    encode(commerce.reconcile_kernel_host_effect(&decode(command)?, policy))
                }
            }
        })
    }
    fn resolve(&mut self, env: Env, output: Value) -> Result<JsUnknown> {
        env.to_js_value(&output)
    }
}
