import { hostEffectDigest } from './kernel-host-digest.js';
import { hostToolDomains, requiresEndpoint } from './kernel-host/tools.js';
import {
  checkedArgs,
  deepFreeze,
  publicArguments,
  strictHostInputShape,
} from './kernel-host/input.js';
import { checkActor, executeLocal, localSummary, supportsLocal } from './kernel-host/local.js';
import { checkoutCommands, prepareCheckout, checkoutSummary } from './kernel-host/checkout.js';
import { prepareFiles, fileHash } from './kernel-host/files.js';
import path from 'node:path';
import { isWebhookConfiguration, webhookOperation } from './kernel-host/webhooks.js';
import { writeReport, writesReport } from './kernel-host/reports.js';
import { supportsImport, prepareImport } from './kernel-host/imports.js';
import { prepareSchedule, scheduleOperations } from './kernel-host/schedules.js';
import { prepareRuntime } from './kernel-host/runtime.js';
import { prepareTreasury } from './kernel-host/treasury.js';
import { prepareChainPayment, chainPaymentOperations } from './kernel-host/chain-payments.js';
import { prepareA2a, a2aHostOperations } from './kernel-host/a2a-operations.js';
import { intelligenceWrites, scopedIntelligence } from './kernel-host/intelligence.js';
import { prepareSync } from './kernel-host/sync.js';
import { prepareConnector } from './kernel-host/connectors.js';
import { prepareProvider } from './kernel-host/provider.js';

export const HOST_CAPABILITY_BY_TOOL = Object.freeze(
  Object.assign(
    Object.create(null),
    Object.fromEntries(Object.keys(hostToolDomains).map((name) => [name, 'host.' + name])),
  ),
);

// Deployment inventory uses the same explicit local registrations as preparation.
export function hostAdapterDelivery(name) {
  if (!Object.hasOwn(hostToolDomains, name)) throw new Error('Unknown host command');
  const domain = hostToolDomains[name];
  if (
    supportsLocal(name) ||
    intelligenceWrites.has(name) ||
    isWebhookConfiguration(name) ||
    checkoutCommands.has(name) ||
    supportsImport(name) ||
    scheduleOperations.has(name) ||
    chainPaymentOperations.has(name) ||
    a2aHostOperations.has(name) ||
    ['agent-runtime', 'composite', 'treasury', 'sync', 'connectors'].includes(domain)
  )
    return 'endpoint';
  if (
    ['shipments', 'tax', 'payments'].includes(domain) ||
    [
      'agent_receipt_dispute',
      'agent_receipt_resolve',
      'agent_receipt_release',
      'agent_receipt_refund',
      'agent_receipt_sweep_yield',
    ].includes(name)
  )
    return 'bundled-provider';
  return 'operator-provider';
}

export function strictHostToolDefinition(tool) {
  return Object.hasOwn(HOST_CAPABILITY_BY_TOOL, tool.name)
    ? { ...tool, inputSchema: strictHostInputShape(tool) }
    : tool;
}

function protectedOptions(name, args, command) {
  if (args.dryRun === true && !supportsImport(name))
    throw new Error('Use kernel preview for a dry run');
  if (
    name.includes('wasm_connector') &&
    (args.verifyStrict === false || args.requireCertified === false || args.force === true)
  )
    throw new Error('Connector execution must retain the configured trust checks');
  if (name === 'audit_anchor_pq_finality' && args.strictCnsa2 === false)
    throw new Error('PQ finality anchoring must retain strict CNSA 2.0 dual-family checks');
  for (const key of ['callbackUrl', 'endpointUrl', 'siteUrl']) {
    if (args[key] !== undefined && !command.allowedUrls?.includes(args[key]))
      throw new Error(`An operator-owned URL binding is required for ${key}`);
  }
  for (const [key, value] of Object.entries(command.bindings ?? {})) {
    if (args[key] !== undefined && hostEffectDigest(args[key]) !== hostEffectDigest(value))
      throw new Error(`Tool argument ${key} does not match its operator binding`);
  }
  if (args.idempotencyKey !== undefined && !args.idempotencyKey)
    throw new Error('An idempotency key cannot be empty');
}

// prepareHostEffect closes over the registered handler and operator-selected adapter.
// An invocation can consume only the arguments fingerprinted in its kernel claim.
export async function prepareHostEffect(name, params, { kernel, toolDef, toolContext }) {
  if (
    !Object.hasOwn(HOST_CAPABILITY_BY_TOOL, name) ||
    toolDef?.name !== name ||
    typeof toolDef.handler !== 'function'
  )
    throw new Error('Unknown registered host operation');
  const scope = {
    principal: kernel.principal.id,
    tenant: kernel.principal.tenantId ?? kernel.principal.tenant_id,
    store: kernel.storeId ?? kernel.store_id,
  };
  if (!scope.principal || !scope.tenant || !scope.store)
    throw new Error('Host effects require a scoped operator principal');
  const capability = HOST_CAPABILITY_BY_TOOL[name];
  const rule = kernel.policy?.commands?.[capability];
  const grants = kernel.principal.capabilities;
  if (
    !rule ||
    !Array.isArray(grants) ||
    !grants.includes(capability) ||
    (rule.required_capabilities ?? []).some((grant) => !grants.includes(grant)) ||
    (rule.allowed_tenant_ids?.length && !rule.allowed_tenant_ids.includes(scope.tenant)) ||
    (rule.allowed_store_ids?.length && !rule.allowed_store_ids.includes(scope.store))
  ) {
    throw new Error('Host effect requires an explicit grant for this principal and store');
  }
  const settings = kernel.hostEffects ?? {};
  const command = deepFreeze(
    structuredClone(Object.hasOwn(settings.commands ?? {}, name) ? settings.commands[name] : {}),
  );
  const args = checkedArgs(toolDef, { ...command.bindings, ...params });
  protectedOptions(name, args, command);
  const wallet = checkActor(name, args, toolContext);
  if (name === 'kernel_create_approval' && args.requestedBy && args.requestedBy !== scope.principal)
    throw new Error('Approval requester identity must match the operator-bound principal');
  if (name === 'kernel_decide_approval' && args.decidedBy && args.decidedBy !== scope.principal)
    throw new Error('Approval decision identity must match the operator-bound principal');
  if (name.startsWith('x402_')) {
    const agentId = toolContext.agentConfig?.agentId ?? scope.principal;
    if (
      args.signature ||
      args.publicKey ||
      (args.keyId !== undefined && args.keyId !== command.bindings?.keyId) ||
      (args.agentId && args.agentId !== agentId) ||
      (args.payerAgentId && args.payerAgentId !== agentId) ||
      (args.payeeAgentId &&
        args.payeeAgentId !==
          (name === 'x402_record_incoming_settlement'
            ? (command.bindings?.payeeAgentId ?? agentId)
            : command.bindings?.payeeAgentId))
    )
      throw new Error('x402 signing and key selection require a delegated operator identity');
  }
  if (name.startsWith('erc8004_')) {
    if (
      !wallet ||
      !command.bindings?.registry ||
      args.agentId !== (command.bindings?.agentId ?? scope.principal) ||
      (args.ownerAddress && args.ownerAddress !== wallet)
    )
      throw new Error('A registry and delegated identity are required');
  }
  const domain = hostToolDomains[name];
  const composite = domain === 'composite';
  const providerConfig =
    command.provider && Object.hasOwn(settings.providers ?? {}, command.provider)
      ? settings.providers[command.provider]
      : null;
  if (command.provider && !providerConfig)
    throw new Error('Configured host effect provider is missing');
  if (providerConfig && requiresEndpoint(name))
    throw new Error('Command requires its scoped endpoint adapter');
  const provider = providerConfig ? prepareProvider(providerConfig) : null;
  const webhook =
    !provider && isWebhookConfiguration(name)
      ? webhookOperation(name, settings.webhooks?.[name])
      : null;
  const checkout =
    !provider && checkoutCommands.has(name)
      ? await prepareCheckout(name, args, toolContext, command)
      : null;
  const importer = supportsImport(name)
    ? await prepareImport(name, args, toolContext, command, scope, settings)
    : null;
  const schedule = scheduleOperations.has(name)
    ? prepareSchedule(name, args, toolContext, scope, command)
    : null;
  const runtime =
    !provider &&
    domain === 'agent-runtime' &&
    !['agent_start_loop', 'agent_stop_loop'].includes(name)
      ? prepareRuntime(name, args, toolContext, scope, settings)
      : null;
  const chain =
    !provider && chainPaymentOperations.has(name)
      ? await prepareChainPayment(name, args, toolContext, scope, settings, command, toolDef)
      : null;
  const a2a =
    !provider && a2aHostOperations.has(name)
      ? prepareA2a(name, args, toolContext, scope, command)
      : null;
  const treasury =
    !provider && domain === 'treasury'
      ? await prepareTreasury(name, args, toolContext, scope, command)
      : null;
  const sync =
    !provider && domain === 'sync'
      ? await prepareSync(name, args, toolContext, settings.sync, scope)
      : null;
  const connector =
    !provider && domain === 'connectors'
      ? await prepareConnector(name, args, settings.connectors)
      : null;
  const local =
    !provider &&
    !composite &&
    !webhook &&
    !checkout &&
    !connector &&
    !sync &&
    !runtime &&
    !importer &&
    !schedule &&
    !treasury &&
    !chain &&
    !a2a;
  if (local && !supportsLocal(name) && !intelligenceWrites.has(name))
    throw new Error(`No scoped host effect adapter configured for ${name}`);
  if (
    local &&
    name.startsWith('a2a_') &&
    !name.startsWith('a2a_batch_') &&
    (!wallet || !toolContext.a2aStore)
  )
    throw new Error('This A2A operation requires a store-scoped service and a delegated wallet');
  if (local && name === 'a2a_save_checkpoint' && !toolContext.commerce?._checkpointService)
    throw new Error('The scoped checkpoint service is unavailable');
  const files = await prepareFiles(name, args, settings.fileRoots, toolContext.dbPath);
  const reportsDirectory = writesReport(name)
    ? (settings.fileRoots?.reports ??
      (toolContext.dbPath && toolContext.dbPath !== ':memory:'
        ? path.resolve(toolContext.dbPath) + '.reports'
        : null))
    : null;
  if (writesReport(name) && local && !reportsDirectory)
    throw new Error('A private report directory is required for an in-memory store');
  const proofs = new WeakMap();
  const frozenArgs = deepFreeze(args);
  const publicIntent = deepFreeze({
    args_digest: hostEffectDigest(frozenArgs),
    context_digest: hostEffectDigest({
      scope,
      name,
      wallet: wallet ?? null,
      adapter:
        importer?.binding ??
        schedule?.binding ??
        runtime?.binding ??
        a2a?.binding ??
        chain?.binding ??
        treasury?.binding ??
        sync?.binding ??
        connector?.binding ??
        webhook?.binding ??
        provider?.publicBinding ??
        (composite ? 'governed-children-v1' : 'embedded-v1'),
      command_configuration: command,
      policy_storage: domain === 'policies' ? (toolContext.policyEngine?.storePath ?? null) : null,
      file_roots: files.bindings,
      reports: reportsDirectory,
    }),
    effect: {
      tool: name,
      ...publicArguments(frozenArgs),
      ...(checkout ? { checkout: checkout.binding } : {}),
      ...(chain
        ? {
            settlement: {
              payer: chain.binding.wallet,
              recipient: chain.binding.receiver,
              amount: chain.binding.amount ?? args.amount ?? null,
              asset: chain.binding.token,
              network: chain.binding.rail,
            },
          }
        : {}),
      ...(treasury
        ? {
            price: treasury.binding.price,
            target: treasury.binding.target,
            source_asset: treasury.binding.source,
          }
        : {}),
      ...(importer ? { import: importer.binding } : {}),
      ...(connector
        ? {
            connector: {
              id: args.connectorId,
              version: connector.binding.version,
              module_sha256: connector.binding.sha256 ?? files.inputs.wasmPath,
            },
          }
        : {}),
      ...(Object.keys(files.inputs).length ? { file_checksums: files.inputs } : {}),
    },
  });
  return Object.freeze({
    args: frozenArgs,
    publicIntent,
    ...(importer && {
      previewOnly: importer.previewOnly,
      observeReceipt: importer.observeReceipt,
      previewResult: () => importer.preview({ ...frozenArgs, ...files.changes }, files.inputs),
    }),
    async invoke(actual, execution) {
      if (hostEffectDigest(actual) !== publicIntent.args_digest)
        throw new Error('Host arguments do not match the authorized claim');
      await files.recheck();
      let result, summary;
      if (composite) {
        const { invokeKernelComposite, proveKernelComposite } =
          await import('./kernel-composites.js');
        result = await invokeKernelComposite(name, actual, execution, toolContext);
        const proof = proveKernelComposite(result);
        if (proof && result && typeof result === 'object') proofs.set(result, proof);
        return result;
      } else if (checkout) {
        result = await checkout.execute(actual, execution);
        summary = checkoutSummary(name, result);
      } else if (importer) {
        const imported = await importer.execute(
          { ...actual, ...files.changes },
          execution,
          files.inputs,
        );
        result = imported.result;
        if (imported.proof) {
          proofs.set(result, imported.proof);
          return result;
        }
        summary = imported.summary;
      } else if (schedule) {
        result = await schedule.execute(actual, execution);
        summary = result;
      } else if (runtime) {
        ({ result, summary } = await runtime.execute(actual, execution));
      } else if (a2a) {
        result = await a2a.execute(actual, execution);
        summary = result;
      } else if (!provider && intelligenceWrites.has(name)) {
        result = await scopedIntelligence(name, actual, toolContext, scope);
        summary = result;
      } else if (chain) {
        result = await chain.execute(actual, execution);
        summary = result;
      } else if (treasury) {
        result = await treasury.execute(actual, execution);
        summary = result;
      } else if (sync) {
        ({ result, summary } = await sync.execute(actual, execution, toolDef));
      } else if (connector) {
        ({ result, summary } = await connector.execute({ ...actual, ...files.changes }));
      } else if (webhook) {
        result = await webhook.execute(actual);
        summary = { source: result.source };
      } else if (provider) {
        const response = await provider.execute({
          tool: name,
          args: actual,
          scope,
          publicIntent,
          ...execution,
        });
        result = response.result;
        if (
          result &&
          typeof result === 'object' &&
          !Array.isArray(result) &&
          result.success !== false &&
          !result.error &&
          !result.preview &&
          !result.dryRun
        )
          summary = { provider: provider.publicBinding.id, reference: response.reference };
      } else {
        result = await executeLocal(name, { ...actual, ...files.changes }, toolContext, toolDef, {
          ...execution,
          principalId: scope.principal,
          tenantId: scope.tenant,
          storeId: scope.store,
        });
        summary = localSummary(name, actual, result);
        if (summary && (name === 'export_full_data' || name === 'backup_database'))
          summary.artifact = {
            file: files.changes.exportPath ?? files.changes.backupPath,
            sha256: await fileHash(files.changes.exportPath ?? files.changes.backupPath),
            mediaType: name === 'export_full_data' ? 'application/json' : 'application/vnd.sqlite3',
          };
      }
      if (summary && result && typeof result === 'object') {
        if (local && writesReport(name))
          summary = {
            ...summary,
            artifact: await writeReport(result, reportsDirectory, execution),
          };
        proofs.set(result, { confirmed: true, summary: deepFreeze(summary) });
      }
      return result;
    },
    proveResult(result) {
      return proofs.get(result) ?? { confirmed: false };
    },
    publicResult(result) {
      const proof = proofs.get(result);
      return proof?.confirmed ? structuredClone(proof.summary) : undefined;
    },
  });
}
