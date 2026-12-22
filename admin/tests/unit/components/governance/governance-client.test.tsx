/**
 * Component tests for the Governance Control Plane (`/governance`):
 * - Engine telemetry & cryptographic audit chain status rendering
 * - Portable bundle export & offline tamper-detecting verification
 * - Durable budget commitments inspection
 * - Preview-first + typed-confirmation guard on budget provisioning
 */

import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

const useEmbeddedDataMock = vi.fn();
vi.mock('@/hooks/use-embedded-data', () => ({
  useEmbeddedData: (fetcher: () => Promise<unknown>, options?: unknown) =>
    useEmbeddedDataMock(fetcher, options),
}));

const exportGovernanceAuditBundle = vi.fn();
const verifyGovernanceAuditBundle = vi.fn();
const getGovernanceBudgetCommitments = vi.fn();
const provisionGovernanceBudget = vi.fn();
const getGovernancePqcPostureAction = vi.fn();
const exportGovernanceStateProof = vi.fn();
const verifyGovernanceStateProof = vi.fn();
const verifyGovernanceSignedCheckpoint = vi.fn();
const verifyGovernancePqFinality = vi.fn();
const verifyGovernanceCnsa2Payload = vi.fn();
const listGovernancePqFinalityCheckpoints = vi.fn();
const anchorGovernancePqFinalityCheckpoint = vi.fn();
const listGovernanceApprovals = vi.fn();
const decideGovernanceApproval = vi.fn();
const getGovernanceOutboxHealth = vi.fn();
const listGovernanceOutboxDeadLetters = vi.fn();
const redriveGovernanceOutboxDeadLetter = vi.fn();

vi.mock('@/app/actions/governance', () => ({
  getGovernanceOverview: vi.fn(),
  exportGovernanceAuditBundle: (...args: unknown[]) => exportGovernanceAuditBundle(...args),
  verifyGovernanceAuditBundle: (...args: unknown[]) => verifyGovernanceAuditBundle(...args),
  getGovernanceBudgetCommitments: (...args: unknown[]) => getGovernanceBudgetCommitments(...args),
  provisionGovernanceBudget: (...args: unknown[]) => provisionGovernanceBudget(...args),
  getGovernancePqcPostureAction: (...args: unknown[]) => getGovernancePqcPostureAction(...args),
  exportGovernanceStateProof: (...args: unknown[]) => exportGovernanceStateProof(...args),
  verifyGovernanceStateProof: (...args: unknown[]) => verifyGovernanceStateProof(...args),
  verifyGovernanceSignedCheckpoint: (...args: unknown[]) =>
    verifyGovernanceSignedCheckpoint(...args),
  verifyGovernancePqFinality: (...args: unknown[]) => verifyGovernancePqFinality(...args),
  verifyGovernanceCnsa2Payload: (...args: unknown[]) => verifyGovernanceCnsa2Payload(...args),
  listGovernancePqFinalityCheckpoints: (...args: unknown[]) =>
    listGovernancePqFinalityCheckpoints(...args),
  anchorGovernancePqFinalityCheckpoint: (...args: unknown[]) =>
    anchorGovernancePqFinalityCheckpoint(...args),
  listGovernanceApprovals: (...args: unknown[]) => listGovernanceApprovals(...args),
  decideGovernanceApproval: (...args: unknown[]) => decideGovernanceApproval(...args),
  getGovernanceOutboxHealth: (...args: unknown[]) => getGovernanceOutboxHealth(...args),
  listGovernanceOutboxDeadLetters: (...args: unknown[]) => listGovernanceOutboxDeadLetters(...args),
  redriveGovernanceOutboxDeadLetter: (...args: unknown[]) =>
    redriveGovernanceOutboxDeadLetter(...args),
}));

import GovernanceClient from '@/components/governance/governance-client';

afterEach(() => {
  vi.clearAllMocks();
});

const sampleOverview = {
  supported: true,
  engine: {
    backend: 'sqlite',
    healthy: true,
    databaseReachable: true,
    databaseError: null,
    checkedAt: '2026-11-24T00:00:00Z',
    ordersCreated: 12,
    paymentsCompleted: 9,
    cartsCreated: 15,
    policyEvaluations: 24,
    policyDenials: 2,
    requests: 120,
    errors: 0,
    p95Ms: 1.8,
    p99Ms: 3.4,
  },
  audit: {
    valid: true,
    entries: 8,
    headHash: '0123456789abcdef0123456789abcdef',
    firstInvalidSequence: null,
  },
  checkpoint: {
    contractVersion: '1.0',
    algorithm: 'sha256-jcs-v1',
    entries: 8,
    headHash: '0123456789abcdef0123456789abcdef',
    generatedAt: '2026-11-24T00:00:00Z',
    checkpointHash: 'fedcba9876543210fedcba9876543210',
  },
  budgets: [
    {
      budgetId: 'budget:ops:2026',
      principalId: 'agent:buyer-1',
      tenantId: 'tenant:prod',
      storeId: 'store:main',
      currency: 'USD',
      limitAmount: '500.00',
      committedAmount: '125.50',
      availableAmount: '374.50',
      validFrom: '2026-01-01T00:00:00Z',
      expiresAt: '2027-01-01T00:00:00Z',
    },
  ],
};

function mockOverview(refetch = vi.fn()) {
  getGovernancePqcPostureAction.mockResolvedValue({
    strictMode: true,
    defaultPolicy: 'cnsa2_strict',
    verifierEngine: 'wasm',
    postQuantumAvailable: true,
    hashAlgorithm: 'sha384-jcs-v1',
    signatureSuites: ['mldsa87-sha384', 'ed25519+mldsa87-sha384'],
    kemSuite: 'ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM',
  });
  listGovernancePqFinalityCheckpoints.mockResolvedValue({
    finalizedEpoch: null,
    finalizedSequence: 0,
    latestCheckpointSha384: null,
    total: 0,
    checkpoints: [],
  });
  useEmbeddedDataMock.mockReturnValue({
    data: sampleOverview,
    isLoading: false,
    error: null,
    refetch,
  });
  return refetch;
}

describe('GovernanceClient', () => {
  it('renders engine telemetry, verified audit chain status, and exact-decimal budgets', async () => {
    mockOverview();
    render(<GovernanceClient />);

    expect(screen.getByText(/Governance & Economic Budgets/i)).toBeInTheDocument();
    expect(screen.getByText('sqlite')).toBeInTheDocument();
    expect(screen.getByText('8 sealed')).toBeInTheDocument();
    expect(screen.getByText('budget:ops:2026')).toBeInTheDocument();
    expect(screen.getByText('374.50 USD')).toBeInTheDocument();
    await waitFor(() => {
      expect(screen.getByText(/CNSA 2\.0 Strict$/i)).toBeInTheDocument();
    });
  });

  it('exports a portable bundle and verifies tampered vs valid results offline', async () => {
    mockOverview();
    exportGovernanceAuditBundle.mockResolvedValue('{"contract_version":"1.0","entries":[]}');
    verifyGovernanceAuditBundle.mockResolvedValue({
      valid: false,
      entries: 8,
      headHash: 'abc',
      firstInvalidSequence: 3,
      algorithm: 'sha256-jcs-v1',
    });

    render(<GovernanceClient />);

    fireEvent.click(screen.getByRole('button', { name: /Export portable bundle/i }));
    await waitFor(() => {
      expect(exportGovernanceAuditBundle).toHaveBeenCalledTimes(1);
    });

    fireEvent.click(screen.getByRole('button', { name: /Verify bundle offline/i }));
    await waitFor(() => {
      expect(screen.getByText(/Tamper \/ Integrity Failure/i)).toBeInTheDocument();
      expect(screen.getByText(/First invalid sequence: #3/i)).toBeInTheDocument();
    });
  });

  it('inspects immutable budget commitments on demand', async () => {
    mockOverview();
    getGovernanceBudgetCommitments.mockResolvedValue([
      {
        commandId: 'cmd-123',
        idempotencyKey: 'idem-pay-1',
        budgetId: 'budget:ops:2026',
        amount: '125.50',
        currency: 'USD',
        createdAt: '2026-11-24T00:00:00Z',
      },
    ]);

    render(<GovernanceClient />);
    fireEvent.click(screen.getByRole('button', { name: /Inspect debits/i }));

    await waitFor(() => {
      expect(getGovernanceBudgetCommitments).toHaveBeenCalledWith('budget:ops:2026', 50);
      expect(screen.getByText('idem-pay-1')).toBeInTheDocument();
    });
  });

  it('enforces preview-first and exact typed budget-ID confirmation before applying', async () => {
    const refetch = mockOverview();
    provisionGovernanceBudget
      .mockResolvedValueOnce({
        mode: 'preview',
        actor: 'admin-1',
        budget: {
          budgetId: 'budget:new:1',
          principalId: 'agent:ops',
          tenantId: null,
          storeId: null,
          currency: 'USD',
          limitAmount: '500.00',
          committedAmount: '0',
          availableAmount: '500.00',
          validFrom: '2026-01-01T00:00:00Z',
          expiresAt: '2027-01-01T00:00:00Z',
        },
        warnings: ['No tenantId or storeId scope set.'],
      })
      .mockResolvedValueOnce({
        mode: 'applied',
        actor: 'admin-1',
        budget: {
          budgetId: 'budget:new:1',
          principalId: 'agent:ops',
          tenantId: null,
          storeId: null,
          currency: 'USD',
          limitAmount: '500.00',
          committedAmount: '0',
          availableAmount: '500.00',
          validFrom: '2026-01-01T00:00:00Z',
          expiresAt: '2027-01-01T00:00:00Z',
        },
        warnings: [],
      });

    render(<GovernanceClient />);

    fireEvent.change(screen.getByPlaceholderText('budget:agent:q4-2026'), {
      target: { value: 'budget:new:1' },
    });
    fireEvent.change(screen.getByPlaceholderText('agent:buyer-prod'), {
      target: { value: 'agent:ops' },
    });
    fireEvent.click(screen.getByRole('button', { name: /Preview budget/i }));

    await waitFor(() => {
      expect(screen.getByText(/Preview Only — Not Persisted/i)).toBeInTheDocument();
    });

    const confirmButton = screen.getByRole('button', { name: /Confirm & provision budget/i });
    expect(confirmButton).toBeDisabled();

    fireEvent.change(screen.getByLabelText('Confirm budget ID'), {
      target: { value: 'budget:new:1' },
    });
    expect(confirmButton).toBeEnabled();

    fireEvent.click(confirmButton);
    await waitFor(() => {
      expect(provisionGovernanceBudget).toHaveBeenLastCalledWith(
        expect.objectContaining({ budgetId: 'budget:new:1', apply: true }),
      );
      expect(refetch).toHaveBeenCalled();
    });
  });

  it('exports and verifies CNSA 2.0 SHA-384 state proofs and quorums under cnsa2_strict', async () => {
    mockOverview();
    exportGovernanceStateProof.mockResolvedValue(
      '{"schema_version":"stateset.state_proof.v1","hash_algorithm":"sha384-jcs-v1"}',
    );
    verifyGovernanceStateProof.mockResolvedValue({
      mode: 'quorum',
      valid: true,
      securityPolicy: 'cnsa2_strict',
      verifierEngine: 'wasm',
      storeId: 'store:prod',
      hashAlgorithm: 'sha384-jcs-v1',
      expectedRoot: 'a'.repeat(96),
      actualRoot: 'a'.repeat(96),
      signerId: null,
      threshold: 2,
      validSigners: ['cfo@stateset.example', 'auditor@stateset.example'],
      errors: [],
    });

    render(<GovernanceClient />);

    await waitFor(() => {
      expect(screen.getByText(/CNSA 2\.0 Strict$/i)).toBeInTheDocument();
      expect(screen.getByText(/PQC Engine: wasm/i)).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole('button', { name: /Export SHA-384 state proof/i }));
    await waitFor(() => {
      expect(exportGovernanceStateProof).toHaveBeenCalledTimes(1);
    });

    fireEvent.click(screen.getByRole('button', { name: /Verify state proof offline/i }));
    await waitFor(() => {
      expect(verifyGovernanceStateProof).toHaveBeenCalledWith(
        expect.objectContaining({ securityPolicy: 'cnsa2_strict', requiredThreshold: 2 }),
      );
      expect(screen.getByText(/Proof Valid/i)).toBeInTheDocument();
      expect(
        screen.getByText(
          /Verified signers \(2\/2\): cfo@stateset\.example, auditor@stateset\.example/i,
        ),
      ).toBeInTheDocument();
    });
  });

  it('switches to Signed Audit Checkpoints tab and verifies a CNSA 2.0 checkpoint', async () => {
    mockOverview();
    verifyGovernanceSignedCheckpoint.mockResolvedValue({
      valid: true,
      securityPolicy: 'cnsa2_strict',
      verifierEngine: 'native',
      algorithm: 'mldsa87-sha384',
      signerId: 'operator:prod-cnsa2',
      keyId: 'pq-k1',
      checkpointHash: 'b'.repeat(96),
      entries: 14,
    });

    render(<GovernanceClient />);

    await waitFor(() => {
      expect(screen.getByRole('tab', { name: /Signed Audit Checkpoints/i })).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole('tab', { name: /Signed Audit Checkpoints/i }));
    fireEvent.change(screen.getByLabelText(/Required Signer ID/i), {
      target: { value: 'operator:prod-cnsa2' },
    });
    fireEvent.change(screen.getByLabelText(/Signed Audit Checkpoint JSON/i), {
      target: { value: '{"algorithm":"mldsa87-sha384"}' },
    });
    fireEvent.change(screen.getByLabelText(/PqcCheckpointKeyRegistry JSON/i), {
      target: { value: '{"version":"2.0","keys":{}}' },
    });
    fireEvent.click(screen.getByRole('button', { name: /Verify signed checkpoint/i }));

    await waitFor(() => {
      expect(verifyGovernanceSignedCheckpoint).toHaveBeenCalledWith(
        expect.objectContaining({
          requiredSigner: 'operator:prod-cnsa2',
          securityPolicy: 'cnsa2_strict',
        }),
      );
      expect(screen.getByText(/Checkpoint Signature Valid/i)).toBeInTheDocument();
      expect(screen.getByText(/Key: pq-k1/i)).toBeInTheDocument();
    });
  });

  it('switches to Dual-Family PQ Hard Finality tab, verifies, anchors, and updates timeline', async () => {
    mockOverview();
    listGovernancePqFinalityCheckpoints
      .mockResolvedValueOnce({
        finalizedEpoch: null,
        finalizedSequence: 0,
        latestCheckpointSha384: null,
        total: 0,
        checkpoints: [],
      })
      .mockResolvedValueOnce({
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
      });
    const finalityVerification = {
      finalized: true,
      verifierEngine: 'native' as const,
      checkpointSha384: 'c'.repeat(96),
      epoch: 1,
      startSequence: 1,
      endSequence: 100,
      quorumThreshold: 2,
      requireDualFamily: true,
      verifiedWitnesses: ['witness:hash-slh-dsa', 'witness:lattice-primary'],
      verifiedFamilies: ['hash-based', 'module-lattice'] as Array<'module-lattice' | 'hash-based'>,
      rejectedAttestations: [],
      errors: [],
    };
    verifyGovernancePqFinality.mockResolvedValue(finalityVerification);
    anchorGovernancePqFinalityCheckpoint.mockResolvedValue({
      mode: 'applied',
      anchored: true,
      idempotentReplay: false,
      verification: finalityVerification,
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
    });

    render(<GovernanceClient />);

    await waitFor(() => {
      expect(
        screen.getByRole('tab', { name: /Dual-Family PQ Hard Finality/i }),
      ).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole('tab', { name: /Dual-Family PQ Hard Finality/i }));
    fireEvent.change(screen.getByLabelText(/Dual-Family PQ Hard Finality Checkpoint/i), {
      target: { value: '{"schema_version":"stateset.pq_finality_vector.v1"}' },
    });
    fireEvent.click(screen.getByRole('button', { name: /Verify PQ hard finality/i }));

    await waitFor(() => {
      expect(verifyGovernancePqFinality).toHaveBeenCalledWith(
        expect.objectContaining({
          enforceStrictDualFamily: true,
        }),
      );
      expect(screen.getByText(/PQ Hard Finalized/i)).toBeInTheDocument();
      expect(screen.getByText('module-lattice')).toBeInTheDocument();
      expect(screen.getByText('hash-based')).toBeInTheDocument();
      expect(
        screen.getByText(
          /Verified witnesses \(2\/2\): witness:hash-slh-dsa, witness:lattice-primary/i,
        ),
      ).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole('button', { name: /Anchor verified checkpoint/i }));

    await waitFor(() => {
      expect(anchorGovernancePqFinalityCheckpoint).toHaveBeenCalledWith(
        expect.objectContaining({
          apply: true,
          enforceStrictDualFamily: true,
        }),
      );
      expect(screen.getByText(/Finalized Epoch #1 \(seq ≤ 100\)/i)).toBeInTheDocument();
    });
  });

  it('switches to ML-KEM-1024 Payloads tab and inspects a CNSA 2.0 encrypted envelope', async () => {
    mockOverview();
    verifyGovernanceCnsa2Payload.mockResolvedValue({
      valid: true,
      profile: 'cnsa-2.0',
      kem: 'mlkem1024',
      kdf: 'HKDF-SHA384',
      aead: 'AES-256-GCM',
      recipientCount: 1,
      decrypted: true,
      verifierEngine: 'native',
      aadHex: '7a9ca2b44dd0a56ffa4d5140d2b187d46bc300537abd19028e55ea61665f993f',
      errors: [],
    });

    render(<GovernanceClient />);

    await waitFor(() => {
      expect(screen.getByRole('tab', { name: /ML-KEM-1024 Payloads/i })).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole('tab', { name: /ML-KEM-1024 Payloads/i }));
    fireEvent.change(screen.getByLabelText(/CNSA 2\.0 Encrypted Payload Envelope/i), {
      target: { value: '{"enc_version":4,"profile":"cnsa-2.0"}' },
    });
    fireEvent.click(screen.getByRole('button', { name: /Inspect CNSA 2\.0 payload/i }));

    await waitFor(() => {
      expect(verifyGovernanceCnsa2Payload).toHaveBeenCalledWith({
        documentJson: '{"enc_version":4,"profile":"cnsa-2.0"}',
        seedHex: undefined,
      });
      expect(screen.getByText(/CNSA 2\.0 Envelope Valid/i)).toBeInTheDocument();
      expect(screen.getByText(/Decrypted \(native\)/i)).toBeInTheDocument();
    });
  });
});
