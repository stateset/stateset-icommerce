use super::{ErrCode, Handle, guard, wrap};
use napi::{Env, JsUnknown, Task, bindgen_prelude::*};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use stateset_core::KernelPolicy;

type TaskRunner = Box<dyn FnOnce() -> Result<Value> + Send>;

/// Runs on a libuv worker so a synchronous PostgreSQL backend can use its
/// own live runtime without blocking the JavaScript event loop.
pub struct HostEffectTask {
    runner: Option<TaskRunner>,
}

impl HostEffectTask {
    fn new(runner: impl FnOnce() -> Result<Value> + Send + 'static) -> Self {
        Self { runner: Some(Box::new(runner)) }
    }
}

pub(super) fn begin_host_effect_task(
    commerce: Handle,
    command: Value,
    policy: Value,
) -> HostEffectTask {
    HostEffectTask::new(move || {
        let commerce = commerce.get()?;
        let policy: KernelPolicy = decode(policy)?;
        encode(commerce.begin_kernel_host_effect(&decode(command)?, policy))
    })
}

pub(super) fn finish_host_effect_task(
    commerce: Handle,
    command: Value,
    policy: Value,
    confirmation: Value,
) -> HostEffectTask {
    HostEffectTask::new(move || {
        let commerce = commerce.get()?;
        let policy: KernelPolicy = decode(policy)?;
        encode(commerce.finish_kernel_host_effect(
            &decode(command)?,
            policy,
            &decode(confirmation)?,
        ))
    })
}

pub(super) fn reconcile_host_effect_task(
    commerce: Handle,
    command: Value,
    policy: Value,
) -> HostEffectTask {
    HostEffectTask::new(move || {
        let commerce = commerce.get()?;
        let policy: KernelPolicy = decode(policy)?;
        encode(commerce.reconcile_kernel_host_effect(&decode(command)?, policy))
    })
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
            let runner = self.runner.take().ok_or_else(|| {
                wrap(ErrCode::Internal, "Kernel host effect task already executed", "empty task")
            })?;
            runner()
        })
    }
    fn resolve(&mut self, env: Env, output: Value) -> Result<JsUnknown> {
        env.to_js_value(&output)
    }
}
