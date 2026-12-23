/**
 * Audit Export & Compliance Tools Module
 *
 * MCP tool definitions for querying, exporting, and managing the persistent
 * audit log. Wraps the AuditStore class for MCP consumption.
 */

import { z } from 'zod';
import {
  verifyPqFinalityCheckpointOffline,
  verifyQuorumStateProofWithPolicy,
  verifySignedStateProofWithPolicy,
  verifyStateProofOffline,
} from '../../bin/stateset-verify.js';
import { buildLiveStateProof } from './state-proof-builder.js';

/**
 * The audit log of the server this tool runs in (`context.getAuditStore`, or
 * the sibling of `context.dbPath`), never the per-machine `~/.stateset/audit.db`.
 *
 * @param {object} ctx - tool handler context
 */
async function resolveAuditStore(ctx) {
  if (typeof ctx?.getAuditStore === 'function') return ctx.getAuditStore();
  if (ctx?.dbPath && ctx.dbPath !== ':memory:') {
    const { getAuditStoreForDb } = await import('../audit-store.js');
    return getAuditStoreForDb(ctx.dbPath);
  }
  throw new Error(
    'This tool needs the server audit log (context.getAuditStore or a file dbPath); it does not fall back to ~/.stateset.',
  );
}

function resolveKernelAudit(commerce) {
  if (!commerce || typeof commerce !== 'object') return null;
  const raw = commerce.kernelAudit;
  if (typeof raw === 'function') return raw.call(commerce);
  return raw ?? null;
}

function resolveApprovals(commerce) {
  if (!commerce || typeof commerce !== 'object') return null;
  const raw = commerce.approvals;
  if (typeof raw === 'function') return raw.call(commerce);
  return raw ?? null;
}

function resolveOutbox(commerce) {
  if (!commerce || typeof commerce !== 'object') return null;
  const raw = commerce.outbox;
  if (typeof raw === 'function') return raw.call(commerce);
  return raw ?? null;
}

function parseMaybeJson(value) {
  return typeof value === 'string' ? JSON.parse(value) : value;
}

/**
 * Audit tool definitions
 */
export const auditTools = [
  {
    name: 'audit_query',
    description:
      'Query the audit log with optional filters. Returns recent permission checks and tool executions.',
    inputSchema: {
      tool: z.string().min(1).optional().describe('Filter by tool name'),
      result: z
        .enum(['allowed', 'denied', 'executed'])
        .optional()
        .describe('Filter by result type'),
      since: z
        .string()
        .min(1)
        .optional()
        .describe('ISO 8601 timestamp to filter from (e.g. 2026-03-01T00:00:00Z)'),
      limit: z
        .number()
        .int()
        .positive()
        .max(500)
        .optional()
        .describe('Maximum entries to return (default: 50)'),
    },
    permission: 'read',
    handler: async ({ params, ...ctx }) => {
      try {
        const store = await resolveAuditStore(ctx);
        const entries = store.query({
          tool: params.tool || null,
          result: params.result || null,
          since: params.since || null,
          limit: params.limit || 50,
        });
        return {
          success: true,
          count: entries.length,
          entries,
        };
      } catch (err) {
        return { success: false, error: err.message };
      }
    },
  },

  {
    name: 'audit_summary',
    description:
      'Get a summary of audit activity including total entries, breakdown by result type, and most active tools.',
    inputSchema: {
      since: z.string().min(1).optional().describe('ISO 8601 timestamp to summarize from'),
    },
    permission: 'read',
    handler: async ({ params, ...ctx }) => {
      try {
        const store = await resolveAuditStore(ctx);
        const totalCount = store.count();

        // Query recent entries for breakdown
        const entries = store.query({
          since: params.since || null,
          limit: 10000,
        });

        const byResult = {};
        const byTool = {};
        for (const entry of entries) {
          byResult[entry.result] = (byResult[entry.result] || 0) + 1;
          byTool[entry.tool] = (byTool[entry.tool] || 0) + 1;
        }

        // Top 10 most active tools
        const topTools = Object.entries(byTool)
          .sort((a, b) => b[1] - a[1])
          .slice(0, 10)
          .map(([tool, count]) => ({ tool, count }));

        return {
          success: true,
          totalEntries: totalCount,
          queriedEntries: entries.length,
          since: params.since || null,
          byResult,
          topTools,
          denialRate:
            entries.length > 0
              ? `${(((byResult.denied || 0) / entries.length) * 100).toFixed(1)}%`
              : '0%',
        };
      } catch (err) {
        return { success: false, error: err.message };
      }
    },
  },

  {
    name: 'audit_export',
    description:
      'Export the full audit log for compliance purposes. Returns all entries with metadata for external archival.',
    inputSchema: {
      since: z.string().min(1).optional().describe('ISO 8601 timestamp to export from'),
      limit: z
        .number()
        .int()
        .positive()
        .max(50000)
        .optional()
        .describe('Maximum entries to export (default: 10000)'),
      format: z.enum(['json', 'csv']).optional().describe('Export format (default: json)'),
    },
    permission: 'admin',
    handler: async ({ params, ...ctx }) => {
      try {
        const store = await resolveAuditStore(ctx);
        const exported = store.export({
          since: params.since || null,
          limit: params.limit || 10000,
        });

        if (params.format === 'csv') {
          const headers = 'id,timestamp,tool,result,reason,level,session_id,agent';
          const rows = exported.entries.map((e) =>
            [
              e.id,
              e.timestamp,
              e.tool,
              e.result,
              (e.reason || '').replace(/,/g, ';'),
              e.level,
              e.session_id || '',
              e.agent || '',
            ].join(','),
          );
          return {
            success: true,
            format: 'csv',
            exportedAt: exported.exportedAt,
            totalEntries: exported.totalEntries,
            exportedEntries: exported.entries.length,
            csv: [headers, ...rows].join('\n'),
          };
        }

        return {
          success: true,
          format: 'json',
          ...exported,
          exportedEntries: exported.entries.length,
        };
      } catch (err) {
        return { success: false, error: err.message };
      }
    },
  },

  {
    name: 'audit_retention',
    description:
      'Run audit log retention cleanup. Removes entries older than the configured retention period (default: 90 days).',
    inputSchema: {},
    permission: 'admin',
    handler: async ({ allowApply, ...ctx }) => {
      if (!allowApply) {
        return {
          success: false,
          error: 'Audit retention cleanup requires --apply flag.',
          hint: 'Run with --apply to remove old audit entries.',
          wouldDo: 'Delete audit log entries older than the retention period',
        };
      }
      try {
        const store = await resolveAuditStore(ctx);
        const beforeCount = store.count();
        store.cleanup();
        const afterCount = store.count();
        return {
          success: true,
          message: 'Audit log cleanup completed',
          entriesBefore: beforeCount,
          entriesAfter: afterCount,
          entriesRemoved: beforeCount - afterCount,
        };
      } catch (err) {
        return { success: false, error: err.message };
      }
    },
  },

  {
    name: 'audit_export_state_proof',
    description:
      'Export an offline-verifiable CNSA 2.0 (SHA-384) cryptographic Merkle state proof bundle over the live store (orders ledger, inventory on-hand, GL trial balance, and audit chain).',
    inputSchema: {
      storeId: z
        .string()
        .min(1)
        .optional()
        .describe('Logical store identifier embedded in the proof (default: store:default)'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      try {
        const proof = await buildLiveStateProof({
          commerce,
          storeId: params.storeId || 'store:default',
        });
        return { success: true, proof };
      } catch (err) {
        return { success: false, error: err instanceof Error ? err.message : String(err) };
      }
    },
  },

  {
    name: 'audit_verify_state_proof',
    description:
      'Verify a CNSA 2.0 (SHA-384) store state proof, a signed state proof (Ed25519, ML-DSA-87, or hybrid), or an M-of-N algorithm-agile quorum state proof completely offline under an explicit security policy.',
    inputSchema: {
      proof: z.record(z.any()).optional().describe('Unsigned VerifiableStateProof JSON object'),
      signedProof: z
        .record(z.any())
        .optional()
        .describe('Single-signer SignedStateProof JSON object (Ed25519, ML-DSA-87, or hybrid)'),
      publicKeyHex: z
        .string()
        .min(64)
        .max(5184)
        .optional()
        .describe('Hex verifying key (64-char Ed25519 or 5184-char ML-DSA-87; with signedProof)'),
      trustedKey: z
        .record(z.any())
        .optional()
        .describe(
          'Tagged QuorumTrustedKey object ({ algorithm, public_key_hex | ed25519_public_key_hex + mldsa87_public_key_hex }) for signedProof',
        ),
      quorumProof: z
        .record(z.any())
        .optional()
        .describe('Multi-signer M-of-N QuorumSignedStateProof JSON object'),
      trustedKeys: z
        .record(z.string())
        .optional()
        .describe('Map of signer_id -> 64-char hex Ed25519 public key (with quorumProof)'),
      trustedPqcKeys: z
        .record(z.record(z.any()))
        .optional()
        .describe(
          'Map of signer_id -> QuorumTrustedKey (supports Ed25519, ML-DSA-87, and Ed25519+ML-DSA-87 quorums)',
        ),
      requiredThreshold: z
        .number()
        .int()
        .positive()
        .optional()
        .describe('Required distinct trusted signers M (with quorumProof)'),
      securityPolicy: z
        .enum(['legacy_compatible', 'post_quantum_required', 'cnsa2_strict'])
        .optional()
        .describe(
          'Signature enforcement policy: legacy_compatible (default), post_quantum_required, or cnsa2_strict',
        ),
    },
    permission: 'read',
    handler: async ({ params }) => {
      try {
        const policy = params.securityPolicy || 'legacy_compatible';
        if (params.quorumProof) {
          const threshold = params.requiredThreshold ?? params.quorumProof.threshold ?? 2;
          const keys = params.trustedPqcKeys || params.trustedKeys || {};
          const verification = verifyQuorumStateProofWithPolicy(
            params.quorumProof,
            keys,
            threshold,
            policy,
          );
          return {
            success: verification.valid,
            mode: 'quorum',
            securityPolicy: policy,
            verification,
          };
        }
        if (params.signedProof) {
          const verification = verifySignedStateProofWithPolicy(
            params.signedProof,
            params.trustedKey ?? params.publicKeyHex ?? '',
            policy,
          );
          return {
            success: verification.valid,
            mode: 'signed',
            securityPolicy: policy,
            verification,
          };
        }
        if (params.proof) {
          const verification = verifyStateProofOffline(params.proof);
          return { success: verification.valid, mode: 'unsigned', verification };
        }
        return {
          success: false,
          error:
            'Provide one of proof, signedProof (+ publicKeyHex or trustedKey), or quorumProof (+ trustedKeys or trustedPqcKeys).',
        };
      } catch (err) {
        return { success: false, error: err instanceof Error ? err.message : String(err) };
      }
    },
  },

  {
    name: 'audit_verify_pq_finality',
    description:
      'Verify a dual-family post-quantum hard-finality checkpoint (VES_PQ_FINALITY_SHA384_V1: ML-DSA-87 lattice + LMS-SHA256/SLH-DSA-SHA2-128s hash-based witness quorum) completely offline.',
    inputSchema: {
      checkpoint: z
        .record(z.any())
        .optional()
        .describe(
          'PqFinalityCheckpoint JSON object or conformance vector envelope ({ checkpoint, policy, expected_checkpoint_sha384? })',
        ),
      policy: z
        .record(z.any())
        .optional()
        .describe(
          'PqFinalityPolicy JSON object ({ quorum_threshold, require_dual_family, witnesses }; optional if embedded in checkpoint envelope)',
        ),
      expectedCheckpointSha384: z
        .string()
        .length(96)
        .optional()
        .describe('Optional expected 96-char hex SHA-384 checkpoint digest to cross-check'),
      enforceStrictDualFamily: z
        .boolean()
        .optional()
        .describe('When true, rejects policies with require_dual_family=false fail-closed'),
    },
    permission: 'read',
    handler: async ({ params }) => {
      try {
        if (!params.checkpoint || typeof params.checkpoint !== 'object') {
          return {
            success: false,
            error:
              'Provide checkpoint (PqFinalityCheckpoint or { checkpoint, policy } envelope) to verify.',
          };
        }
        const doc = params.checkpoint;
        const checkpoint =
          doc.checkpoint && typeof doc.checkpoint === 'object' ? doc.checkpoint : doc;
        const policyRaw = params.policy ?? doc.policy;
        const policy =
          policyRaw?.policy && typeof policyRaw.policy === 'object' ? policyRaw.policy : policyRaw;
        if (!policy || typeof policy !== 'object') {
          return {
            success: false,
            error:
              'Provide policy ({ quorum_threshold, require_dual_family, witnesses }) or embed it in checkpoint envelope.',
          };
        }
        const verification = verifyPqFinalityCheckpointOffline(checkpoint, policy);
        if (
          params.enforceStrictDualFamily === true &&
          (policy.require_dual_family === false || policy.requireDualFamily === false)
        ) {
          verification.finalized = false;
          verification.errors.push(
            'CNSA 2.0 strict mode requires policy.require_dual_family = true',
          );
        }
        const expected = params.expectedCheckpointSha384 ?? doc.expected_checkpoint_sha384;
        if (
          typeof expected === 'string' &&
          expected.toLowerCase() !== String(verification.checkpoint_sha384 || '').toLowerCase()
        ) {
          verification.finalized = false;
          verification.errors.push(
            `expected_checkpoint_sha384 mismatch: expected ${expected}, got ${verification.checkpoint_sha384}`,
          );
        }
        return {
          success: verification.finalized,
          verification,
        };
      } catch (err) {
        return { success: false, error: err instanceof Error ? err.message : String(err) };
      }
    },
  },

  {
    name: 'audit_list_pq_finality_checkpoints',
    description:
      'List durably anchored dual-family post-quantum hard-finality checkpoints (ML-DSA-87 + SLH-DSA-SHA2-128s) persisted in the store kernel audit chain, ordered from highest epoch descending.',
    inputSchema: {
      limit: z
        .number()
        .int()
        .positive()
        .max(500)
        .optional()
        .describe('Maximum anchored checkpoints to return (default: 50, max: 500)'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      try {
        const audit = resolveKernelAudit(commerce);
        if (!audit || typeof audit.listPqFinalityCheckpoints !== 'function') {
          return {
            success: false,
            error:
              'Store kernelAudit.listPqFinalityCheckpoints() is unavailable on this commerce engine handle.',
          };
        }
        const raw = await audit.listPqFinalityCheckpoints(params?.limit ?? 50);
        const summary = parseMaybeJson(raw);
        return {
          success: true,
          ...summary,
        };
      } catch (err) {
        return { success: false, error: err instanceof Error ? err.message : String(err) };
      }
    },
  },

  {
    name: 'audit_anchor_pq_finality',
    description:
      'Verify and durably anchor a dual-family post-quantum hard-finality checkpoint (VES_PQ_FINALITY_SHA384_V1) into the store kernel audit chain. Preview-only by default; pass --apply to persist. Enforces strict CNSA 2.0 dual-family quorum, SHA-384 chain continuity, and equivocation protection.',
    inputSchema: {
      checkpoint: z
        .record(z.any())
        .optional()
        .describe(
          'PqFinalityCheckpoint JSON object or conformance vector envelope ({ checkpoint, policy, expected_checkpoint_sha384? })',
        ),
      policy: z
        .record(z.any())
        .optional()
        .describe(
          'PqFinalityPolicy JSON object ({ quorum_threshold, require_dual_family, witnesses }; optional if embedded in checkpoint envelope)',
        ),
      expectedCheckpointSha384: z
        .string()
        .length(96)
        .optional()
        .describe('Optional expected 96-char hex SHA-384 checkpoint digest to cross-check'),
      strictCnsa2: z
        .boolean()
        .optional()
        .describe('Require dual-family quorum (module-lattice + hash-based). Default: true'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      try {
        if (!params?.checkpoint || typeof params.checkpoint !== 'object') {
          return {
            success: false,
            anchored: false,
            error:
              'Provide checkpoint (PqFinalityCheckpoint or { checkpoint, policy } envelope) to anchor.',
          };
        }
        const doc = params.checkpoint;
        const checkpoint =
          doc.checkpoint && typeof doc.checkpoint === 'object' ? doc.checkpoint : doc;
        const policyRaw = params.policy ?? doc.policy;
        const policy =
          policyRaw?.policy && typeof policyRaw.policy === 'object' ? policyRaw.policy : policyRaw;
        if (!policy || typeof policy !== 'object') {
          return {
            success: false,
            anchored: false,
            error:
              'Provide policy ({ quorum_threshold, require_dual_family, witnesses }) or embed it in checkpoint envelope.',
          };
        }

        const strictCnsa2 = params.strictCnsa2 !== false;
        const verification = verifyPqFinalityCheckpointOffline(checkpoint, policy);
        if (
          strictCnsa2 &&
          (policy.require_dual_family === false || policy.requireDualFamily === false)
        ) {
          verification.finalized = false;
          verification.errors.push(
            'CNSA 2.0 strict mode requires policy.require_dual_family = true',
          );
        }
        const expected = params.expectedCheckpointSha384 ?? doc.expected_checkpoint_sha384 ?? null;
        if (
          typeof expected === 'string' &&
          expected.toLowerCase() !== String(verification.checkpoint_sha384 || '').toLowerCase()
        ) {
          verification.finalized = false;
          verification.errors.push(
            `expected_checkpoint_sha384 mismatch: expected ${expected}, got ${verification.checkpoint_sha384}`,
          );
        }

        if (!verification.finalized) {
          return {
            success: false,
            anchored: false,
            error: `PQ finality verification failed: ${verification.errors.join('; ') || 'checkpoint not finalized'}`,
            verification,
          };
        }

        if (!allowApply) {
          return {
            success: true,
            preview: true,
            anchored: false,
            wouldDo: `Anchor verified dual-family PQ finality checkpoint epoch #${checkpoint.epoch} (seq ${checkpoint.start_sequence}..${checkpoint.end_sequence}, sha384=${verification.checkpoint_sha384})`,
            hint: 'Run with --apply to durably persist this verified PQ finality checkpoint.',
            verification,
          };
        }

        const audit = resolveKernelAudit(commerce);
        if (!audit || typeof audit.anchorPqFinalityCheckpoint !== 'function') {
          return {
            success: false,
            anchored: false,
            error:
              'Store kernelAudit.anchorPqFinalityCheckpoint() is unavailable on this commerce engine handle.',
            verification,
          };
        }

        const raw = await audit.anchorPqFinalityCheckpoint(
          JSON.stringify(checkpoint),
          JSON.stringify(policy),
          expected,
          strictCnsa2,
        );
        const anchored = parseMaybeJson(raw);
        return {
          success: Boolean(anchored?.anchored),
          ...anchored,
          verification,
        };
      } catch (err) {
        return {
          success: false,
          anchored: false,
          error: err instanceof Error ? err.message : String(err),
        };
      }
    },
  },

  {
    name: 'kernel_list_approvals',
    description:
      'List persistent multi-agent approval queue requests with optional status, requester, tenant, store, or command filters.',
    inputSchema: {
      status: z
        .enum(['pending', 'approved', 'denied', 'expired', 'cancelled'])
        .optional()
        .describe('Filter by approval request status'),
      requestedBy: z.string().min(1).optional().describe('Filter by requesting principal ID'),
      tenantId: z.string().min(1).optional().describe('Filter by tenant ID'),
      storeId: z.string().min(1).optional().describe('Filter by store ID'),
      commandType: z.string().min(1).optional().describe('Filter by gated command type'),
      limit: z
        .number()
        .int()
        .positive()
        .max(500)
        .optional()
        .describe('Maximum approval records to return (default: 50, max: 500)'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      try {
        const approvals = resolveApprovals(commerce);
        if (!approvals || typeof approvals.list !== 'function') {
          return {
            success: false,
            error: 'Store approvals.list() is unavailable on this commerce engine handle.',
          };
        }
        const rows = await approvals.list({
          status: params?.status,
          requestedBy: params?.requestedBy,
          tenantId: params?.tenantId,
          storeId: params?.storeId,
          commandType: params?.commandType,
          limit: params?.limit ?? 50,
        });
        return {
          success: true,
          count: rows.length,
          approvals: rows,
        };
      } catch (err) {
        return { success: false, error: err instanceof Error ? err.message : String(err) };
      }
    },
  },

  {
    name: 'kernel_get_approval',
    description:
      'Fetch one persistent kernel approval request by UUID or idempotency key, optionally including minted ApprovalEvidence for approved requests.',
    inputSchema: {
      id: z.string().min(1).optional().describe('Approval request UUID'),
      idempotencyKey: z
        .string()
        .min(1)
        .optional()
        .describe('Command idempotency key bound to the approval request'),
      includeEvidence: z
        .boolean()
        .optional()
        .describe(
          'Include minted ApprovalEvidence JSON when the request is approved (default: false)',
        ),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      try {
        const approvals = resolveApprovals(commerce);
        if (!approvals || typeof approvals.get !== 'function') {
          return {
            success: false,
            error: 'Store approvals.get() is unavailable on this commerce engine handle.',
          };
        }
        if (!params?.id && !params?.idempotencyKey) {
          return { success: false, error: 'Provide either id or idempotencyKey.' };
        }
        const record = params.id
          ? await approvals.get(params.id)
          : await approvals.getByIdempotencyKey(params.idempotencyKey);
        if (!record) {
          return { success: false, error: 'Approval request not found.' };
        }
        let evidence = null;
        if (params.includeEvidence && record.status === 'approved') {
          evidence = parseMaybeJson(await approvals.evidenceFor(record.id));
        }
        return {
          success: true,
          approval: record,
          ...(evidence ? { evidence } : {}),
        };
      } catch (err) {
        return { success: false, error: err instanceof Error ? err.message : String(err) };
      }
    },
  },

  {
    name: 'kernel_create_approval',
    description:
      'Enqueue a persistent multi-agent approval request for a policy-gated command. Preview-only by default; pass --apply to persist.',
    inputSchema: {
      commandType: z.string().min(1).describe('Governed command type requiring approval'),
      targetIdempotencyKey: z
        .string()
        .min(1)
        .describe('Stable idempotency key of the gated command awaiting approval'),
      requestedBy: z
        .string()
        .min(1)
        .optional()
        .describe(
          'Requesting principal ID (bound to the authenticated principal in strict kernel mode)',
        ),
      scope: z.string().min(1).optional().describe('Policy scope (defaults to commandType)'),
      tenantId: z.string().min(1).optional().describe('Optional tenant scope'),
      storeId: z.string().min(1).optional().describe('Optional store scope'),
      reason: z.string().min(1).optional().describe('Human-readable justification for review'),
      amountExact: z
        .string()
        .regex(/^\d+(?:\.\d+)?$/, 'amountExact must be a non-negative base-10 decimal string')
        .optional()
        .describe('Exact base-10 monetary amount string (e.g. "149.99")'),
      currency: z
        .string()
        .length(3)
        .optional()
        .describe('ISO-4217 3-letter currency code (default: USD when amountExact is set)'),
      payloadSummary: z
        .record(z.any())
        .optional()
        .describe('Structured summary of the command payload for operator review'),
      expiresAt: z.string().min(1).optional().describe('Optional RFC 3339 future expiry timestamp'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply, extra }) => {
      try {
        const requestedBy = extra?.principalId ?? params?.requestedBy;
        if (!requestedBy) {
          return { success: false, error: 'requestedBy is required.' };
        }
        const tenantId = extra?.tenantId ?? params?.tenantId;
        const storeId = extra?.storeId ?? params?.storeId;

        if (!allowApply) {
          return {
            success: true,
            preview: true,
            wouldDo: `Create pending approval request for ${params.commandType} (key=${params.targetIdempotencyKey}, requestedBy=${requestedBy})`,
            hint: 'Run with --apply to persist this approval request.',
          };
        }

        const approvals = resolveApprovals(commerce);
        if (!approvals || typeof approvals.create !== 'function') {
          return {
            success: false,
            error: 'Store approvals.create() is unavailable on this commerce engine handle.',
          };
        }
        const approval = await approvals.create({
          commandType: params.commandType,
          idempotencyKey: params.targetIdempotencyKey,
          requestedBy,
          tenantId,
          storeId,
          scope: params.scope ?? params.commandType,
          reason: params.reason,
          amountExact: params.amountExact,
          currency: params.currency,
          payloadSummaryJson: params.payloadSummary
            ? JSON.stringify(params.payloadSummary)
            : undefined,
          expiresAt: params.expiresAt,
        });
        return {
          success: true,
          approval,
        };
      } catch (err) {
        return { success: false, error: err instanceof Error ? err.message : String(err) };
      }
    },
  },

  {
    name: 'kernel_decide_approval',
    description:
      'Approve or deny a pending persistent kernel approval request. Enforces non-self-approval fail-closed and mints ApprovalEvidence on approval. Preview-only by default; pass --apply to persist.',
    inputSchema: {
      id: z.string().min(1).describe('Approval request UUID'),
      decision: z.enum(['approve', 'deny']).describe('Operator decision'),
      decidedBy: z
        .string()
        .min(1)
        .optional()
        .describe(
          'Deciding operator principal ID (bound to the authenticated principal in strict kernel mode)',
        ),
      note: z.string().min(1).optional().describe('Optional operator review note'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply, extra }) => {
      try {
        const decidedBy = extra?.principalId ?? params?.decidedBy;
        if (!decidedBy) {
          return { success: false, error: 'decidedBy is required.' };
        }
        if (!allowApply) {
          return {
            success: true,
            preview: true,
            wouldDo: `${params.decision === 'approve' ? 'Approve' : 'Deny'} kernel approval ${params.id} as ${decidedBy}`,
            hint: 'Run with --apply to record this operator decision.',
          };
        }

        const approvals = resolveApprovals(commerce);
        if (!approvals || typeof approvals.approve !== 'function') {
          return {
            success: false,
            error: 'Store approvals API is unavailable on this commerce engine handle.',
          };
        }
        const approval =
          params.decision === 'approve'
            ? await approvals.approve(params.id, decidedBy, params.note)
            : await approvals.deny(params.id, decidedBy, params.note);
        let evidence = null;
        if (approval.status === 'approved') {
          evidence = parseMaybeJson(await approvals.evidenceFor(approval.id));
        }
        return {
          success: true,
          approval,
          ...(evidence ? { evidence } : {}),
        };
      } catch (err) {
        return { success: false, error: err instanceof Error ? err.message : String(err) };
      }
    },
  },

  {
    name: 'outbox_delivery_health',
    description:
      'Return live durable transactional kernel_outbox counts (ready, leased, delayed, dead_lettered, published, pending_total).',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      try {
        const outbox = resolveOutbox(commerce);
        if (!outbox || typeof outbox.deliveryHealth !== 'function') {
          return {
            success: false,
            error: 'Store outbox.deliveryHealth() is unavailable on this commerce engine handle.',
          };
        }
        const health = await outbox.deliveryHealth();
        return {
          success: true,
          health,
        };
      } catch (err) {
        return { success: false, error: err instanceof Error ? err.message : String(err) };
      }
    },
  },

  {
    name: 'outbox_list_dead_letters',
    description:
      'List dead-lettered durable kernel_outbox events awaiting operator inspection or redrive.',
    inputSchema: {
      limit: z
        .number()
        .int()
        .positive()
        .max(500)
        .optional()
        .describe('Maximum dead-lettered events to return (default: 50, max: 500)'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      try {
        const outbox = resolveOutbox(commerce);
        if (!outbox || typeof outbox.deadLetters !== 'function') {
          return {
            success: false,
            error: 'Store outbox.deadLetters() is unavailable on this commerce engine handle.',
          };
        }
        const events = await outbox.deadLetters(params?.limit ?? 50);
        return {
          success: true,
          count: events.length,
          events,
        };
      } catch (err) {
        return { success: false, error: err instanceof Error ? err.message : String(err) };
      }
    },
  },

  {
    name: 'outbox_redrive_dead_letter',
    description:
      'Return a dead-lettered durable kernel_outbox event back to the ready delivery queue. Preview-only by default; pass --apply to mutate.',
    inputSchema: {
      id: z.string().min(1).describe('Dead-lettered outbox event UUID'),
      resetAttempts: z
        .boolean()
        .optional()
        .describe('Reset failure attempt counter to zero when redriving (default: true)'),
    },
    permission: 'admin',
    handler: async ({ commerce, params, allowApply }) => {
      try {
        const resetAttempts = params?.resetAttempts !== false;
        if (!allowApply) {
          return {
            success: true,
            preview: true,
            wouldDo: `Redrive dead-lettered outbox event ${params.id} (resetAttempts=${resetAttempts})`,
            hint: 'Run with --apply to redrive this event back to the ready queue.',
          };
        }

        const outbox = resolveOutbox(commerce);
        if (!outbox || typeof outbox.redriveDeadLetter !== 'function') {
          return {
            success: false,
            error:
              'Store outbox.redriveDeadLetter() is unavailable on this commerce engine handle.',
          };
        }
        const redriven = await outbox.redriveDeadLetter(params.id, resetAttempts);
        return {
          success: true,
          eventId: params.id,
          redriven,
          resetAttempts,
        };
      } catch (err) {
        return { success: false, error: err instanceof Error ? err.message : String(err) };
      }
    },
  },
];

export default auditTools;
