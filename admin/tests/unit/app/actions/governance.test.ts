/**
 * Tests for Governance Control Plane server actions:
 * - Session enforcement (`requireAdminSession`) on every read/write action
 * - Administrator role enforcement (`requireFinanceActor`) on budget provisioning
 * - Exact-decimal validation & preview-by-default mutation guard
 */

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { ADMIN_SESSION_COOKIE } from '@/lib/shared/auth-session';

const cookieStore = vi.hoisted(() => new Map<string, { value: string }>());
vi.mock('next/headers', () => ({
  cookies: vi.fn(() =>
    Promise.resolve({
      get: (name: string) => cookieStore.get(name),
      set: (name: string, value: string, _opts?: unknown) => {
        cookieStore.set(name, { value });
      },
      delete: (name: string) => {
        cookieStore.delete(name);
      },
    }),
  ),
}));

const requireFinanceActorMock = vi.fn();
vi.mock('@/lib/shared/finance-actor', () => ({
  requireFinanceActor: () => requireFinanceActorMock(),
}));

vi.mock('@/lib/embedded', () => ({
  governanceApi: {
    getOverview: vi.fn().mockResolvedValue({
      supported: true,
      engine: {
        backend: 'sqlite',
        healthy: true,
        databaseReachable: true,
        databaseError: null,
        checkedAt: '2026-11-24T00:00:00Z',
        ordersCreated: 3,
        paymentsCompleted: 2,
        cartsCreated: 4,
        policyEvaluations: 5,
        policyDenials: 1,
        requests: 20,
        errors: 0,
        p95Ms: 1.2,
        p99Ms: 2.1,
      },
      audit: { valid: true, entries: 5, headHash: 'abc123', firstInvalidSequence: null },
      checkpoint: null,
      budgets: [],
    }),
    exportAuditBundle: vi.fn().mockResolvedValue('{"contract_version":"1.0","entries":[]}'),
    exportStateProof: vi.fn().mockResolvedValue('{"schema_version":"stateset.state_proof.v1"}'),
    verifyAuditBundleOffline: vi.fn().mockResolvedValue({
      valid: true,
      entries: 1,
      headHash: 'abc123',
      firstInvalidSequence: null,
      algorithm: 'sha256-jcs-v1',
    }),
    listBudgetCommitments: vi.fn().mockResolvedValue([]),
    listPqFinalityCheckpoints: vi.fn().mockResolvedValue({
      finalizedEpoch: 1,
      finalizedSequence: 100,
      latestCheckpointSha384: 'c'.repeat(96),
      total: 1,
      checkpoints: [
        {
          epoch: 1,
          tenantId: 'tenant:prod',
          storeId: 'store:main',
          startSequence: 1,
          endSequence: 100,
          merkleRootSha384: 'a'.repeat(96),
          previousCheckpointSha384: null,
          checkpointSha384: 'c'.repeat(96),
          quorumThreshold: 2,
          requireDualFamily: true,
          verifiedWitnesses: ['witness:hash-slh-dsa', 'witness:lattice-primary'],
          verifiedFamilies: ['hash-based', 'module-lattice'],
          anchoredAt: '2026-12-17T00:00:00Z',
        },
      ],
    }),
    anchorPqFinalityCheckpoint: vi.fn().mockResolvedValue({
      anchored: true,
      idempotentReplay: false,
      record: {
        epoch: 1,
        tenantId: 'tenant:prod',
        storeId: 'store:main',
        startSequence: 1,
        endSequence: 100,
        merkleRootSha384: 'a'.repeat(96),
        previousCheckpointSha384: null,
        checkpointSha384: 'c'.repeat(96),
        quorumThreshold: 2,
        requireDualFamily: true,
        verifiedWitnesses: ['witness:hash-slh-dsa', 'witness:lattice-primary'],
        verifiedFamilies: ['hash-based', 'module-lattice'],
        anchoredAt: '2026-12-17T00:00:00Z',
      },
      verification: {
        finalized: true,
        verifierEngine: 'native',
        checkpointSha384: 'c'.repeat(96),
        epoch: 1,
        startSequence: 1,
        endSequence: 100,
        quorumThreshold: 2,
        requireDualFamily: true,
        verifiedWitnesses: ['witness:hash-slh-dsa', 'witness:lattice-primary'],
        verifiedFamilies: ['hash-based', 'module-lattice'],
        rejectedAttestations: [],
        errors: [],
      },
    }),
    provisionBudget: vi.fn().mockImplementation(async (input) => ({
      budgetId: input.budgetId,
      principalId: input.principalId,
      tenantId: input.tenantId ?? null,
      storeId: input.storeId ?? null,
      currency: input.currency,
      limitAmount: input.amount,
      committedAmount: '0',
      availableAmount: input.amount,
      validFrom: input.validFrom,
      expiresAt: input.expiresAt,
    })),
  },
}));

import {
  anchorGovernancePqFinalityCheckpoint,
  exportGovernanceAuditBundle,
  exportGovernanceStateProof,
  getGovernanceBudgetCommitments,
  getGovernanceOverview,
  getGovernancePqcPostureAction,
  listGovernancePqFinalityCheckpoints,
  provisionGovernanceBudget,
  verifyGovernanceAuditBundle,
  verifyGovernanceSignedCheckpoint,
  verifyGovernanceStateProof,
} from '@/app/actions/governance';
import { governanceApi } from '@/lib/embedded';

beforeEach(() => {
  cookieStore.clear();
  vi.clearAllMocks();
  requireFinanceActorMock.mockResolvedValue('admin-user-1');
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
});

const UNAUTHORIZED = { statusCode: 401, code: 'UNAUTHORIZED' };

describe('governance server actions', () => {
  it('rejects every read and write without an admin session', async () => {
    await expect(getGovernanceOverview()).rejects.toMatchObject(UNAUTHORIZED);
    await expect(exportGovernanceAuditBundle()).rejects.toMatchObject(UNAUTHORIZED);
    await expect(verifyGovernanceAuditBundle('{}')).rejects.toMatchObject(UNAUTHORIZED);
    await expect(getGovernancePqcPostureAction()).rejects.toMatchObject(UNAUTHORIZED);
    await expect(exportGovernanceStateProof()).rejects.toMatchObject(UNAUTHORIZED);
    await expect(verifyGovernanceStateProof({ documentJson: '{}' })).rejects.toMatchObject(
      UNAUTHORIZED,
    );
    await expect(
      verifyGovernanceSignedCheckpoint({
        signedCheckpointJson: '{}',
        registryJson: '{}',
        requiredSigner: 'op:1',
      }),
    ).rejects.toMatchObject(UNAUTHORIZED);
    await expect(getGovernanceBudgetCommitments('budget:1')).rejects.toMatchObject(UNAUTHORIZED);
    await expect(listGovernancePqFinalityCheckpoints()).rejects.toMatchObject(UNAUTHORIZED);
    await expect(
      anchorGovernancePqFinalityCheckpoint({ checkpointJson: '{}' }),
    ).rejects.toMatchObject(UNAUTHORIZED);
    await expect(
      provisionGovernanceBudget({
        budgetId: 'budget:1',
        principalId: 'agent:1',
        amount: '100.00',
        currency: 'USD',
        validFrom: '2026-01-01T00:00:00Z',
        expiresAt: '2027-01-01T00:00:00Z',
      }),
    ).rejects.toMatchObject(UNAUTHORIZED);

    expect(governanceApi.getOverview).not.toHaveBeenCalled();
    expect(governanceApi.provisionBudget).not.toHaveBeenCalled();
  });

  describe('with an authenticated admin session', () => {
    beforeEach(() => {
      cookieStore.set(ADMIN_SESSION_COOKIE, { value: 'valid-admin-cookie' });
      vi.stubGlobal(
        'fetch',
        vi.fn().mockResolvedValue({
          ok: true,
          json: async () => ({ authenticated: true, user: { id: 'admin-1', role: 'admin' } }),
        }),
      );
    });

    it('loads overview, exports bundle, verifies offline, and bounds commitment limits', async () => {
      const overview = await getGovernanceOverview();
      expect(overview.engine.backend).toBe('sqlite');

      const bundle = await exportGovernanceAuditBundle();
      expect(bundle).toContain('contract_version');

      const verified = await verifyGovernanceAuditBundle(bundle);
      expect(verified.valid).toBe(true);

      await getGovernanceBudgetCommitments('budget:ops:1', 9999);
      expect(governanceApi.listBudgetCommitments).toHaveBeenCalledWith('budget:ops:1', 250);

      const posture = await getGovernancePqcPostureAction();
      expect(posture.hashAlgorithm).toBe('sha384-jcs-v1');

      const exportedProof = await exportGovernanceStateProof('store:hq');
      expect(exportedProof).toContain('stateset.state_proof.v1');
      expect(governanceApi.exportStateProof).toHaveBeenCalledWith('store:hq');

      const badProof = await verifyGovernanceStateProof({
        documentJson: '{"schema_version":"invalid"}',
        securityPolicy: 'cnsa2_strict',
      });
      expect(badProof.valid).toBe(false);
      expect(badProof.securityPolicy).toBe('cnsa2_strict');

      await expect(
        verifyGovernanceStateProof({
          documentJson: '{}',
          requiredThreshold: 0,
        }),
      ).rejects.toThrow(/positive integer/i);

      const badCp = await verifyGovernanceSignedCheckpoint({
        signedCheckpointJson: '{"algorithm":"ed25519","signer_id":"op:1"}',
        registryJson: '{}',
        requiredSigner: 'op:1',
        securityPolicy: 'cnsa2_strict',
      });
      expect(badCp.valid).toBe(false);
      expect(badCp.error).toMatch(/violates security policy/i);
    });

    it('defaults budget provisioning to preview without mutating the store', async () => {
      const result = await provisionGovernanceBudget({
        budgetId: 'budget:agent:1',
        principalId: 'agent:buyer',
        amount: '250.50',
        currency: 'usd',
        validFrom: '2026-01-01T00:00:00Z',
        expiresAt: '2027-01-01T00:00:00Z',
      });

      expect(result.mode).toBe('preview');
      expect(result.actor).toBe('admin-user-1');
      expect(result.budget.currency).toBe('USD');
      expect(result.budget.limitAmount).toBe('250.50');
      expect(result.warnings.length).toBe(1);
      expect(governanceApi.provisionBudget).not.toHaveBeenCalled();
    });

    it('persists the budget only when apply is explicitly true and actor is authorized', async () => {
      const result = await provisionGovernanceBudget({
        budgetId: 'budget:agent:2',
        principalId: 'agent:buyer',
        tenantId: 'tenant:prod',
        storeId: 'store:main',
        amount: '1000.00',
        currency: 'USD',
        validFrom: '2026-01-01T00:00:00Z',
        expiresAt: '2027-01-01T00:00:00Z',
        apply: true,
      });

      expect(result.mode).toBe('applied');
      expect(result.warnings).toEqual([]);
      expect(governanceApi.provisionBudget).toHaveBeenCalledWith({
        budgetId: 'budget:agent:2',
        principalId: 'agent:buyer',
        tenantId: 'tenant:prod',
        storeId: 'store:main',
        amount: '1000.00',
        currency: 'USD',
        validFrom: '2026-01-01T00:00:00.000Z',
        expiresAt: '2027-01-01T00:00:00.000Z',
      });
    });

    it('rejects non-positive decimals, invalid currency codes, and inverted windows', async () => {
      await expect(
        provisionGovernanceBudget({
          budgetId: 'budget:bad',
          principalId: 'agent:1',
          amount: '-10.00',
          currency: 'USD',
          validFrom: '2026-01-01T00:00:00Z',
          expiresAt: '2027-01-01T00:00:00Z',
          apply: true,
        }),
      ).rejects.toThrow(/positive exact base-10 decimal/i);

      await expect(
        provisionGovernanceBudget({
          budgetId: 'budget:bad',
          principalId: 'agent:1',
          amount: '10.00',
          currency: 'EURO',
          validFrom: '2026-01-01T00:00:00Z',
          expiresAt: '2027-01-01T00:00:00Z',
          apply: true,
        }),
      ).rejects.toThrow(/ISO 4217/i);

      await expect(
        provisionGovernanceBudget({
          budgetId: 'budget:bad',
          principalId: 'agent:1',
          amount: '10.00',
          currency: 'USD',
          validFrom: '2027-01-01T00:00:00Z',
          expiresAt: '2026-01-01T00:00:00Z',
          apply: true,
        }),
      ).rejects.toThrow(/strictly after/i);

      expect(governanceApi.provisionBudget).not.toHaveBeenCalled();
    });

    it('lists PQ finality checkpoints and enforces preview-by-default before anchoring', async () => {
      const timeline = await listGovernancePqFinalityCheckpoints(9999);
      expect(timeline.finalizedEpoch).toBe(1);
      expect(timeline.finalizedSequence).toBe(100);
      expect(governanceApi.listPqFinalityCheckpoints).toHaveBeenCalledWith(500);

      // Preview-by-default does NOT call anchorPqFinalityCheckpoint or requireFinanceActor
      const preview = await anchorGovernancePqFinalityCheckpoint({
        checkpointJson: '{"epoch":1}',
      });
      expect(preview.mode).toBe('preview');
      expect(preview.anchored).toBe(false);
      expect(governanceApi.anchorPqFinalityCheckpoint).not.toHaveBeenCalled();
      expect(requireFinanceActorMock).not.toHaveBeenCalled();

      // Explicit apply=true enforces requireFinanceActor and persists
      const applied = await anchorGovernancePqFinalityCheckpoint({
        checkpointJson: '{"epoch":1}',
        apply: true,
      });
      expect(applied.mode).toBe('applied');
      expect(applied.anchored).toBe(true);
      expect(applied.record?.epoch).toBe(1);
      expect(requireFinanceActorMock).toHaveBeenCalledTimes(1);
      expect(governanceApi.anchorPqFinalityCheckpoint).toHaveBeenCalledTimes(1);
    });
  });
});
