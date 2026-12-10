// The host protocol claims the parent once. Every nested action re-enters the
// same server's schema, permission, policy, scope and kernel dispatch.
import { hostEffectDigest } from './kernel-host-digest.js';

const compositeNames = new Set([
  'agentic_execute_plan',
  'agentic_replay_mutation',
  'delegate_to_agent',
  'handle_fulfillment_exception',
]);

/** Installed by the host on its private tool context. */
export function createKernelChildExecutor({ getDefinition, executeTool }) {
  return async (name, args, identity, index) => {
    const definition = getDefinition(name);
    if (!definition || compositeNames.has(name)) {
      const e = new Error('Delegated tool is unavailable');
      e.outcomeUnknown = false;
      throw e;
    }
    const idempotencyKey =
      'child-' + hostEffectDigest([identity.recordKey ?? identity.commandId, index, name]);
    const childArgs = Object.hasOwn(args, 'idempotencyKey') ? { ...args, idempotencyKey } : args;
    const response = await executeTool(name, childArgs, {
      causationId: identity.commandId,
      correlationId: identity.commandId,
      idempotencyKey,
      ...(identity.deadline && { deadline: identity.deadline }),
    });
    const receipt = response.result?.receipt;
    if (
      !response.ok ||
      response.preview ||
      (definition.permission !== 'read' && (receipt?.status !== 'succeeded' || !receipt.audit_hash))
    ) {
      const error = new Error('Delegated action did not complete');
      // Without a terminal receipt, a lost acknowledgement is indistinguishable
      // from an operation still running in another process.
      error.outcomeUnknown = !(
        receipt?.status === 'rejected' ||
        receipt?.status === 'previewed' ||
        (receipt?.status === 'failed' && receipt.result?.evidence?.outcome !== 'unknown')
      );
      throw error;
    }
    return { result: response.result, receiptId: receipt?.receipt_id ?? null };
  };
}

export async function invokeKernelComposite(name, args, identity, toolContext) {
  const children = [];
  let index = 0;
  const run = async (tool, params) => {
    const child = await toolContext.executeKernelChild(tool, params, identity, index++);
    children.push({ tool, receiptId: child.receiptId });
    return child.result;
  };
  try {
    if (name === 'delegate_to_agent') {
      const planner = toolContext.autonomousEngine;
      if (typeof planner?.planAgentRequest !== 'function')
        return { status: 'failed', code: 'agent_planner_unavailable', children };
      const proposal = await planner.planAgentRequest(
        args.agent_name,
        args.task_description,
        structuredClone(args.context ?? {}),
        toolContext.getToolCatalog(),
      );
      if (!Array.isArray(proposal?.steps) || proposal.steps.length > 100)
        return { status: 'failed', code: 'invalid_agent_plan', children };
      for (const step of proposal.steps) {
        if (
          typeof step?.tool !== 'string' ||
          !step.params ||
          typeof step.params !== 'object' ||
          Array.isArray(step.params)
        )
          return { status: 'failed', code: 'invalid_agent_step', children };
        await run(step.tool, step.params);
      }
      return { status: 'completed', delegatedTo: args.agent_name, children };
    }
    if (name !== 'handle_fulfillment_exception') throw new Error('Unknown governed composite');
    const definition = toolContext.getKernelToolDefinition(name);
    const workflow = await definition.handler({
      params: args,
      allowApply: true,
      runKernelChild: run,
    });
    return {
      status: workflow.success ? 'completed' : 'failed',
      caseId: workflow.caseId,
      execution: workflow.execution,
      children,
    };
  } catch (error) {
    return {
      status: error.outcomeUnknown === false ? 'failed' : 'unknown',
      code: 'child_execution_incomplete',
      children,
    };
  }
}

export function proveKernelComposite(result) {
  const { status, ...summary } = result;
  return { confirmed: status === 'completed', failed: status === 'failed', summary };
}
