'use client';

import { useEffect, useState } from 'react';
import { Card, CardContent, Badge, Button } from '@stateset/design';
import {
  DocumentArrowDownIcon,
  ShieldCheckIcon,
  LockClosedIcon,
} from '@heroicons/react/24/outline';
import {
  anchorGovernancePqFinalityCheckpoint,
  exportGovernanceStateProof,
  getGovernancePqcPostureAction,
  listGovernancePqFinalityCheckpoints,
  verifyGovernanceCnsa2Payload,
  verifyGovernancePqFinality,
  verifyGovernanceSignedCheckpoint,
  verifyGovernanceStateProof,
} from '@/app/actions/governance';
import type {
  AnchorPqFinalityOutput,
  Cnsa2PayloadVerificationOutput,
  GovernancePqcPosture,
  PqFinalityTimelineSummary,
  PqFinalityVerificationOutput,
  SignedCheckpointVerificationOutput,
  StateProofSecurityPolicy,
  StateProofVerificationOutput,
} from '@/lib/governance-types';

function shortDigest(hash: string | null): string {
  if (!hash) return '—';
  return hash.length > 24 ? `${hash.slice(0, 14)}…${hash.slice(-10)}` : hash;
}

const POLICY_OPTIONS: Array<{
  value: StateProofSecurityPolicy;
  label: string;
  description: string;
}> = [
  {
    value: 'cnsa2_strict',
    label: 'CNSA 2.0 Strict (mldsa87-sha384 / hybrid-sha384)',
    description: 'Requires full 48-byte SHA-384 ML-DSA-87 or hybrid signatures; rejects classical Ed25519 and legacy 32-byte truncated PQC.',
  },
  {
    value: 'post_quantum_required',
    label: 'Post-Quantum Required (ML-DSA-87 / hybrid)',
    description: 'Requires ML-DSA-87 (full or legacy); rejects classical-only Ed25519.',
  },
  {
    value: 'legacy_compatible',
    label: 'Legacy Compatible (Ed25519 + ML-DSA-87)',
    description: 'Accepts Ed25519, legacy ML-DSA-87, and full 48-byte SHA-384 CNSA 2.0 signatures.',
  },
];

export function PqcStateProofPanel() {
  const [activeTab, setActiveTab] = useState<
    'state-proof' | 'checkpoint' | 'pq-finality' | 'cnsa2-payload'
  >('state-proof');
  const [posture, setPosture] = useState<GovernancePqcPosture | null>(null);
  const [policy, setPolicy] = useState<StateProofSecurityPolicy>('cnsa2_strict');
  const [storeId, setStoreId] = useState('');
  const [documentJson, setDocumentJson] = useState('');
  const [trustedKeysJson, setTrustedKeysJson] = useState('');
  const [thresholdInput, setThresholdInput] = useState('2');
  const [exporting, setExporting] = useState(false);
  const [verifying, setVerifying] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<StateProofVerificationOutput | null>(null);

  // Signed audit checkpoint verifier state
  const [signedCheckpointJson, setSignedCheckpointJson] = useState('');
  const [registryJson, setRegistryJson] = useState('');
  const [requiredSigner, setRequiredSigner] = useState('');
  const [verifyAt, setVerifyAt] = useState('');
  const [verifyingCp, setVerifyingCp] = useState(false);
  const [cpError, setCpError] = useState<string | null>(null);
  const [cpResult, setCpResult] = useState<SignedCheckpointVerificationOutput | null>(null);

  // Dual-family PQ hard finality verifier & anchored timeline state
  const [finalityCheckpointJson, setFinalityCheckpointJson] = useState('');
  const [finalityPolicyJson, setFinalityPolicyJson] = useState('');
  const [verifyingFinality, setVerifyingFinality] = useState(false);
  const [anchoringFinality, setAnchoringFinality] = useState(false);
  const [finalityError, setFinalityError] = useState<string | null>(null);
  const [finalityResult, setFinalityResult] = useState<PqFinalityVerificationOutput | null>(null);
  const [anchorOutcome, setAnchorOutcome] = useState<AnchorPqFinalityOutput | null>(null);
  const [finalityTimeline, setFinalityTimeline] = useState<PqFinalityTimelineSummary | null>(null);

  // CNSA 2.0 ML-KEM-1024 payload inspector state
  const [kemPayloadJson, setKemPayloadJson] = useState('');
  const [kemSeedHex, setKemSeedHex] = useState('');
  const [verifyingKem, setVerifyingKem] = useState(false);
  const [kemError, setKemError] = useState<string | null>(null);
  const [kemResult, setKemResult] = useState<Cnsa2PayloadVerificationOutput | null>(null);

  const refreshFinalityTimeline = async () => {
    try {
      const summary = await listGovernancePqFinalityCheckpoints(100);
      setFinalityTimeline(summary);
    } catch {
      // Timeline degrades gracefully if session/store is unavailable.
    }
  };

  useEffect(() => {
    let active = true;
    void getGovernancePqcPostureAction()
      .then((loaded) => {
        if (!active) return;
        setPosture(loaded);
        setPolicy(loaded.strictMode ? 'cnsa2_strict' : loaded.defaultPolicy);
      })
      .catch(() => {
        // Posture badge degrades gracefully when offline.
      });
    void Promise.resolve(listGovernancePqFinalityCheckpoints(100))
      .then((summary) => {
        if (!active || !summary) return;
        setFinalityTimeline(summary);
      })
      .catch(() => {
        // Timeline degrades gracefully when offline.
      });
    return () => {
      active = false;
    };
  }, []);

  const handleExportStateProof = async () => {
    setExporting(true);
    setError(null);
    try {
      const json = await exportGovernanceStateProof(storeId || undefined);
      setDocumentJson(json);
      setResult(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to export CNSA 2.0 state proof');
    } finally {
      setExporting(false);
    }
  };

  const handleVerifyStateProof = async () => {
    if (!documentJson.trim()) return;
    setVerifying(true);
    setError(null);
    try {
      const parsedThreshold = Number.parseInt(thresholdInput, 10);
      const output = await verifyGovernanceStateProof({
        documentJson,
        trustedKeysJson: trustedKeysJson.trim() || undefined,
        requiredThreshold:
          Number.isInteger(parsedThreshold) && parsedThreshold > 0 ? parsedThreshold : undefined,
        securityPolicy: policy,
      });
      setResult(output);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'State proof verification failed');
    } finally {
      setVerifying(false);
    }
  };

  const handleVerifySignedCheckpoint = async () => {
    if (!signedCheckpointJson.trim() || !registryJson.trim() || !requiredSigner.trim()) return;
    setVerifyingCp(true);
    setCpError(null);
    try {
      const output = await verifyGovernanceSignedCheckpoint({
        signedCheckpointJson,
        registryJson,
        requiredSigner,
        verifyAt: verifyAt.trim() || undefined,
        securityPolicy: policy,
      });
      setCpResult(output);
    } catch (err) {
      setCpError(err instanceof Error ? err.message : 'Signed checkpoint verification failed');
    } finally {
      setVerifyingCp(false);
    }
  };

  const handleVerifyPqFinality = async () => {
    if (!finalityCheckpointJson.trim()) return;
    setVerifyingFinality(true);
    setFinalityError(null);
    setAnchorOutcome(null);
    try {
      const output = await verifyGovernancePqFinality({
        checkpointJson: finalityCheckpointJson,
        policyJson: finalityPolicyJson.trim() || undefined,
        enforceStrictDualFamily: policy === 'cnsa2_strict',
      });
      setFinalityResult(output);
    } catch (err) {
      setFinalityError(
        err instanceof Error ? err.message : 'Dual-family PQ finality verification failed',
      );
    } finally {
      setVerifyingFinality(false);
    }
  };

  const handleAnchorPqFinality = async () => {
    if (!finalityCheckpointJson.trim()) return;
    setAnchoringFinality(true);
    setFinalityError(null);
    try {
      const output = await anchorGovernancePqFinalityCheckpoint({
        checkpointJson: finalityCheckpointJson,
        policyJson: finalityPolicyJson.trim() || undefined,
        enforceStrictDualFamily: policy === 'cnsa2_strict',
        apply: true,
      });
      setAnchorOutcome(output);
      setFinalityResult(output.verification);
      if (output.anchored) {
        await refreshFinalityTimeline();
      }
    } catch (err) {
      setFinalityError(
        err instanceof Error ? err.message : 'Failed to anchor dual-family PQ finality checkpoint',
      );
    } finally {
      setAnchoringFinality(false);
    }
  };

  const handleVerifyCnsa2Payload = async () => {
    if (!kemPayloadJson.trim()) return;
    setVerifyingKem(true);
    setKemError(null);
    try {
      const output = await verifyGovernanceCnsa2Payload({
        documentJson: kemPayloadJson,
        seedHex: kemSeedHex.trim() || undefined,
      });
      setKemResult(output);
    } catch (err) {
      setKemError(err instanceof Error ? err.message : 'CNSA 2.0 payload inspection failed');
    } finally {
      setVerifyingKem(false);
    }
  };

  const activePolicyMeta = POLICY_OPTIONS.find((item) => item.value === policy);

  return (
    <Card>
      <CardContent className="space-y-4 p-5">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div>
            <div className="flex flex-wrap items-center gap-2">
              <LockClosedIcon className="h-4 w-4 text-ds-accent" aria-hidden="true" />
              <h2 className="text-base font-semibold">
                CNSA 2.0 Post-Quantum State Proofs &amp; Quorum Verifier
              </h2>
              {posture && (
                <Badge variant={posture.strictMode ? 'success' : 'accent'}>
                  {posture.strictMode ? 'CNSA 2.0 Strict' : 'Crypto-Agile'}
                </Badge>
              )}
              {posture && (
                <Badge variant={posture.postQuantumAvailable ? 'success' : 'danger'}>
                  PQC Engine: {posture.verifierEngine}
                </Badge>
              )}
            </div>
            <p className="mt-1 text-xs text-ds-muted-foreground">
              Export a CNSA 2.0 <code>sha384-jcs-v1</code> Merkle state proof or verify unsigned,
              signed (<code>mldsa87-sha384</code>, <code>ed25519+mldsa87-sha384</code>,{' '}
              <code>ed25519</code>), and M-of-N quorum proofs completely offline.
            </p>
          </div>
          <div className="flex items-center gap-2">
            <input
              type="text"
              aria-label="Store ID (optional)"
              value={storeId}
              onChange={(event) => setStoreId(event.target.value)}
              placeholder="store:prod (optional)"
              className="w-40 rounded-lg border border-ds-border bg-ds-background px-2.5 py-1.5 font-mono text-xs"
            />
            <Button
              variant="secondary"
              size="sm"
              disabled={exporting}
              onClick={() => void handleExportStateProof()}
            >
              <DocumentArrowDownIcon className="mr-1.5 h-4 w-4" aria-hidden="true" />
              {exporting ? 'Exporting…' : 'Export SHA-384 state proof'}
            </Button>
          </div>
        </div>

        {posture && (
          <div className="grid gap-3 rounded-lg border border-ds-border bg-ds-muted/30 p-3 text-xs sm:grid-cols-3">
            <div>
              <span className="text-ds-muted-foreground">Merkle Hash Suite</span>
              <p className="font-mono font-medium">{posture.hashAlgorithm}</p>
            </div>
            <div>
              <span className="text-ds-muted-foreground">Allowed Signatures</span>
              <p className="font-mono font-medium">{posture.signatureSuites.join(', ')}</p>
            </div>
            <div>
              <span className="text-ds-muted-foreground">Payload Key Wrap</span>
              <p className="font-mono font-medium">{posture.kemSuite}</p>
            </div>
          </div>
        )}

        <div
          role="tablist"
          aria-label="CNSA 2.0 Verification Surface"
          className="flex flex-wrap gap-2 border-b border-ds-border pb-2"
        >
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === 'state-proof'}
            onClick={() => setActiveTab('state-proof')}
            className={`rounded-md px-3 py-1.5 text-xs font-medium transition-colors ${
              activeTab === 'state-proof'
                ? 'bg-ds-accent/15 text-ds-accent'
                : 'text-ds-muted-foreground hover:text-ds-foreground'
            }`}
          >
            State Proofs &amp; M-of-N Quorums
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === 'checkpoint'}
            onClick={() => setActiveTab('checkpoint')}
            className={`rounded-md px-3 py-1.5 text-xs font-medium transition-colors ${
              activeTab === 'checkpoint'
                ? 'bg-ds-accent/15 text-ds-accent'
                : 'text-ds-muted-foreground hover:text-ds-foreground'
            }`}
          >
            Signed Audit Checkpoints
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === 'pq-finality'}
            onClick={() => setActiveTab('pq-finality')}
            className={`rounded-md px-3 py-1.5 text-xs font-medium transition-colors ${
              activeTab === 'pq-finality'
                ? 'bg-ds-accent/15 text-ds-accent'
                : 'text-ds-muted-foreground hover:text-ds-foreground'
            }`}
          >
            Dual-Family PQ Hard Finality
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === 'cnsa2-payload'}
            onClick={() => setActiveTab('cnsa2-payload')}
            className={`rounded-md px-3 py-1.5 text-xs font-medium transition-colors ${
              activeTab === 'cnsa2-payload'
                ? 'bg-ds-accent/15 text-ds-accent'
                : 'text-ds-muted-foreground hover:text-ds-foreground'
            }`}
          >
            ML-KEM-1024 Payloads
          </button>
        </div>

        <div className="grid gap-3 sm:grid-cols-3">
          <div className="sm:col-span-2">
            <label
              htmlFor="pqc-security-policy"
              className="mb-1 block text-xs font-medium text-ds-muted-foreground"
            >
              Signature Security Policy
            </label>
            <select
              id="pqc-security-policy"
              value={policy}
              onChange={(event) => setPolicy(event.target.value as StateProofSecurityPolicy)}
              className="w-full rounded-lg border border-ds-border bg-ds-background px-2.5 py-1.5 text-xs"
            >
              {POLICY_OPTIONS.map((opt) => (
                <option key={opt.value} value={opt.value}>
                  {opt.label}
                </option>
              ))}
            </select>
            {activePolicyMeta && (
              <p className="mt-1 text-[11px] text-ds-muted-foreground">
                {activePolicyMeta.description}
              </p>
            )}
          </div>
          {activeTab === 'state-proof' ? (
            <div>
              <label
                htmlFor="pqc-quorum-threshold"
                className="mb-1 block text-xs font-medium text-ds-muted-foreground"
              >
                Quorum Threshold (M)
              </label>
              <input
                id="pqc-quorum-threshold"
                type="number"
                min={1}
                value={thresholdInput}
                onChange={(event) => setThresholdInput(event.target.value)}
                className="w-full rounded-lg border border-ds-border bg-ds-background px-2.5 py-1.5 font-mono text-xs"
              />
            </div>
          ) : activeTab === 'checkpoint' ? (
            <div>
              <label
                htmlFor="pqc-checkpoint-signer"
                className="mb-1 block text-xs font-medium text-ds-muted-foreground"
              >
                Required Signer ID
              </label>
              <input
                id="pqc-checkpoint-signer"
                type="text"
                value={requiredSigner}
                onChange={(event) => setRequiredSigner(event.target.value)}
                placeholder="operator:prod-cnsa2"
                className="w-full rounded-lg border border-ds-border bg-ds-background px-2.5 py-1.5 font-mono text-xs"
              />
            </div>
          ) : activeTab === 'pq-finality' ? (
            <div className="rounded-lg border border-ds-border bg-ds-muted/30 p-2.5 text-[11px] text-ds-muted-foreground">
              <span className="font-medium text-ds-foreground">VES_PQ_FINALITY_SHA384_V1</span>
              <p className="mt-0.5">
                Requires independent FIPS 204 <code>ML-DSA-87</code> (module-lattice) + FIPS 205{' '}
                <code>SLH-DSA-SHA2-128s</code> (hash-based) witnesses.
              </p>
            </div>
          ) : (
            <div className="rounded-lg border border-ds-border bg-ds-muted/30 p-2.5 text-[11px] text-ds-muted-foreground">
              <span className="font-medium text-ds-foreground">FIPS 203 Level 5 CNSA 2.0</span>
              <p className="mt-0.5">
                Enforces <code>ML-KEM-1024</code> (1568-byte CT) + <code>HKDF-SHA384</code> +{' '}
                <code>AES-256-GCM</code>; rejects X25519 shares &amp; KDF downgrades.
              </p>
            </div>
          )}
        </div>

        {activeTab === 'state-proof' ? (
          <>
            <div className="space-y-2">
              <label
                htmlFor="pqc-state-proof-json"
                className="block text-xs font-medium text-ds-muted-foreground"
              >
                State Proof, Signed State Proof, or Quorum Vector JSON
              </label>
              <textarea
                id="pqc-state-proof-json"
                rows={5}
                value={documentJson}
                onChange={(event) => setDocumentJson(event.target.value)}
                placeholder='Paste a VerifiableStateProof, SignedStateProof, or QuorumSignedStateProof JSON (or click "Export SHA-384 state proof")…'
                className="w-full rounded-lg border border-ds-border bg-ds-background p-2.5 font-mono text-xs"
              />
            </div>

            <div className="space-y-2">
              <label
                htmlFor="pqc-trusted-keys-json"
                className="block text-xs font-medium text-ds-muted-foreground"
              >
                Trusted Verifying Keys (optional — hex public key, single QuorumTrustedKey JSON, or{' '}
                <code>signer_id -&gt; QuorumTrustedKey</code> map; auto-read from conformance
                vectors)
              </label>
              <textarea
                id="pqc-trusted-keys-json"
                rows={3}
                value={trustedKeysJson}
                onChange={(event) => setTrustedKeysJson(event.target.value)}
                placeholder='Optional: {"cfo@stateset.example": {"algorithm": "mldsa87", "public_key_hex": "..."}}'
                className="w-full rounded-lg border border-ds-border bg-ds-background p-2.5 font-mono text-xs"
              />
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <Button
                size="sm"
                disabled={!documentJson.trim() || verifying}
                onClick={() => void handleVerifyStateProof()}
              >
                <ShieldCheckIcon className="mr-1.5 h-4 w-4" aria-hidden="true" />
                {verifying ? 'Verifying…' : 'Verify state proof offline'}
              </Button>
              {error && <span className="text-xs text-ds-status-error">{error}</span>}
            </div>

            {result && (
              <div
                role="status"
                className="space-y-2 rounded-lg border border-ds-border bg-ds-muted/20 p-3 text-xs"
              >
                <div className="flex flex-wrap items-center gap-2">
                  <Badge variant={result.valid ? 'success' : 'danger'}>
                    {result.valid ? 'Proof Valid' : 'Verification Failed'}
                  </Badge>
                  <Badge variant="accent">mode: {result.mode}</Badge>
                  <Badge variant="accent">policy: {result.securityPolicy}</Badge>
                  <span className="font-mono text-ds-muted-foreground">
                    SHA-384 root: {shortDigest(result.actualRoot)}
                  </span>
                </div>
                {result.storeId && (
                  <p className="font-mono text-ds-muted-foreground">
                    Store: {result.storeId} · Verifier: {result.verifierEngine}
                  </p>
                )}
                {result.validSigners.length > 0 && (
                  <p className="font-mono text-ds-status-success">
                    Verified signers ({result.validSigners.length}
                    {result.threshold ? `/${result.threshold}` : ''}):{' '}
                    {result.validSigners.join(', ')}
                  </p>
                )}
                {result.errors.length > 0 && (
                  <ul className="list-disc space-y-0.5 pl-4 text-ds-status-error">
                    {result.errors.map((errMsg, idx) => (
                      <li key={`${idx}-${errMsg}`}>{errMsg}</li>
                    ))}
                  </ul>
                )}
              </div>
            )}
          </>
        ) : activeTab === 'checkpoint' ? (
          <>
            <div className="space-y-2">
              <label
                htmlFor="pqc-signed-checkpoint-json"
                className="block text-xs font-medium text-ds-muted-foreground"
              >
                Signed Audit Checkpoint JSON (<code>mldsa87-sha384</code>,{' '}
                <code>ed25519+mldsa87-sha384</code>, or <code>ed25519</code>)
              </label>
              <textarea
                id="pqc-signed-checkpoint-json"
                rows={4}
                value={signedCheckpointJson}
                onChange={(event) => setSignedCheckpointJson(event.target.value)}
                placeholder='Paste output from GET /api/v1/kernel/audit/checkpoint?sign=mldsa87-sha384…'
                className="w-full rounded-lg border border-ds-border bg-ds-background p-2.5 font-mono text-xs"
              />
            </div>

            <div className="space-y-2">
              <label
                htmlFor="pqc-checkpoint-registry-json"
                className="block text-xs font-medium text-ds-muted-foreground"
              >
                PqcCheckpointKeyRegistry JSON (v2.0 or v1.0 key registry with validity windows &amp;
                revocation flags)
              </label>
              <textarea
                id="pqc-checkpoint-registry-json"
                rows={4}
                value={registryJson}
                onChange={(event) => setRegistryJson(event.target.value)}
                placeholder='{"version":"2.0","keys":{"pq-k1":{"signer_id":"operator:prod-cnsa2","algorithm":"mldsa87-sha384","mldsa87_public_key_hex":"...","valid_from":"2026-01-01T00:00:00Z","valid_until":"2028-01-01T00:00:00Z","revoked":false}}}'
                className="w-full rounded-lg border border-ds-border bg-ds-background p-2.5 font-mono text-xs"
              />
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <input
                type="text"
                aria-label="Verification timestamp (optional RFC 3339)"
                value={verifyAt}
                onChange={(event) => setVerifyAt(event.target.value)}
                placeholder="Verify at (optional ISO timestamp)"
                className="w-64 rounded-lg border border-ds-border bg-ds-background px-2.5 py-1.5 font-mono text-xs"
              />
              <Button
                size="sm"
                disabled={
                  !signedCheckpointJson.trim() ||
                  !registryJson.trim() ||
                  !requiredSigner.trim() ||
                  verifyingCp
                }
                onClick={() => void handleVerifySignedCheckpoint()}
              >
                <ShieldCheckIcon className="mr-1.5 h-4 w-4" aria-hidden="true" />
                {verifyingCp ? 'Verifying…' : 'Verify signed checkpoint'}
              </Button>
              {cpError && <span className="text-xs text-ds-status-error">{cpError}</span>}
            </div>

            {cpResult && (
              <div
                role="status"
                className="space-y-2 rounded-lg border border-ds-border bg-ds-muted/20 p-3 text-xs"
              >
                <div className="flex flex-wrap items-center gap-2">
                  <Badge variant={cpResult.valid ? 'success' : 'danger'}>
                    {cpResult.valid ? 'Checkpoint Signature Valid' : 'Checkpoint Rejected'}
                  </Badge>
                  {cpResult.algorithm && <Badge variant="accent">{cpResult.algorithm}</Badge>}
                  <Badge variant="accent">policy: {cpResult.securityPolicy}</Badge>
                  <span className="font-mono text-ds-muted-foreground">
                    Hash: {shortDigest(cpResult.checkpointHash)}
                  </span>
                </div>
                {cpResult.signerId && (
                  <p className="font-mono text-ds-muted-foreground">
                    Signer: {cpResult.signerId} · Key: {cpResult.keyId ?? '—'} · Verifier:{' '}
                    {cpResult.verifierEngine}
                  </p>
                )}
                {cpResult.error && <p className="text-ds-status-error">{cpResult.error}</p>}
              </div>
            )}
          </>
        ) : activeTab === 'pq-finality' ? (
          <>
            <div className="space-y-2">
              <label
                htmlFor="pqc-finality-checkpoint-json"
                className="block text-xs font-medium text-ds-muted-foreground"
              >
                Dual-Family PQ Hard Finality Checkpoint or Conformance Vector JSON (
                <code>VES_PQ_FINALITY_SHA384_V1</code>)
              </label>
              <textarea
                id="pqc-finality-checkpoint-json"
                rows={5}
                value={finalityCheckpointJson}
                onChange={(event) => setFinalityCheckpointJson(event.target.value)}
                placeholder='Paste a PqFinalityCheckpoint JSON or bindings/test-vectors/pq-finality-dual-family-v1.json…'
                className="w-full rounded-lg border border-ds-border bg-ds-background p-2.5 font-mono text-xs"
              />
            </div>

            <div className="space-y-2">
              <label
                htmlFor="pqc-finality-policy-json"
                className="block text-xs font-medium text-ds-muted-foreground"
              >
                PQ Finality Witness Policy JSON (optional when embedded in vector envelope)
              </label>
              <textarea
                id="pqc-finality-policy-json"
                rows={3}
                value={finalityPolicyJson}
                onChange={(event) => setFinalityPolicyJson(event.target.value)}
                placeholder='Optional: {"quorum_threshold":2,"require_dual_family":true,"witnesses":{...}}'
                className="w-full rounded-lg border border-ds-border bg-ds-background p-2.5 font-mono text-xs"
              />
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <Button
                size="sm"
                disabled={!finalityCheckpointJson.trim() || verifyingFinality || anchoringFinality}
                onClick={() => void handleVerifyPqFinality()}
              >
                <ShieldCheckIcon className="mr-1.5 h-4 w-4" aria-hidden="true" />
                {verifyingFinality ? 'Verifying…' : 'Verify PQ hard finality'}
              </Button>
              <Button
                size="sm"
                variant="secondary"
                disabled={!finalityCheckpointJson.trim() || verifyingFinality || anchoringFinality}
                onClick={() => void handleAnchorPqFinality()}
              >
                <LockClosedIcon className="mr-1.5 h-4 w-4" aria-hidden="true" />
                {anchoringFinality ? 'Anchoring…' : 'Anchor verified checkpoint'}
              </Button>
              {finalityError && <span className="text-xs text-ds-status-error">{finalityError}</span>}
            </div>

            {anchorOutcome && anchorOutcome.anchored && (
              <div
                role="status"
                className="flex flex-wrap items-center gap-2 rounded-lg border border-ds-border bg-ds-muted/20 px-3 py-2 text-xs"
              >
                <Badge variant="success">
                  {anchorOutcome.idempotentReplay ? 'Already Anchored (Idempotent)' : 'Anchored'}
                </Badge>
                {anchorOutcome.record && (
                  <span className="font-mono text-ds-muted-foreground">
                    epoch #{anchorOutcome.record.epoch} ({anchorOutcome.record.startSequence}..=
                    {anchorOutcome.record.endSequence}) · SHA-384:{' '}
                    {shortDigest(anchorOutcome.record.checkpointSha384)}
                  </span>
                )}
              </div>
            )}

            {finalityResult && (
              <div
                role="status"
                className="space-y-2 rounded-lg border border-ds-border bg-ds-muted/20 p-3 text-xs"
              >
                <div className="flex flex-wrap items-center gap-2">
                  <Badge variant={finalityResult.finalized ? 'success' : 'danger'}>
                    {finalityResult.finalized ? 'PQ Hard Finalized' : 'Not Finalized'}
                  </Badge>
                  {finalityResult.verifiedFamilies.map((family) => (
                    <Badge key={family} variant="accent">
                      {family}
                    </Badge>
                  ))}
                  {finalityResult.epoch !== null && (
                    <Badge variant="accent">
                      epoch #{finalityResult.epoch} ({finalityResult.startSequence}..=
                      {finalityResult.endSequence})
                    </Badge>
                  )}
                  <span className="font-mono text-ds-muted-foreground">
                    SHA-384: {shortDigest(finalityResult.checkpointSha384)}
                  </span>
                </div>
                {finalityResult.verifiedWitnesses.length > 0 && (
                  <p className="font-mono text-ds-status-success">
                    Verified witnesses ({finalityResult.verifiedWitnesses.length}/
                    {finalityResult.quorumThreshold}): {finalityResult.verifiedWitnesses.join(', ')}
                  </p>
                )}
                {finalityResult.rejectedAttestations.length > 0 && (
                  <p className="font-mono text-ds-muted-foreground">
                    Rejected attestations: {finalityResult.rejectedAttestations.join('; ')}
                  </p>
                )}
                {finalityResult.errors.length > 0 && (
                  <ul className="list-disc space-y-0.5 pl-4 text-ds-status-error">
                    {finalityResult.errors.map((errMsg, idx) => (
                      <li key={`${idx}-${errMsg}`}>{errMsg}</li>
                    ))}
                  </ul>
                )}
              </div>
            )}

            <div className="space-y-2 rounded-lg border border-ds-border bg-ds-muted/10 p-3 text-xs">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="font-medium">Anchored PQ Hard Finality Timeline</span>
                <div className="flex flex-wrap items-center gap-2">
                  <Badge variant={finalityTimeline?.finalizedEpoch ? 'success' : 'accent'}>
                    {finalityTimeline?.finalizedEpoch
                      ? `Finalized Epoch #${finalityTimeline.finalizedEpoch} (seq ≤ ${finalityTimeline.finalizedSequence})`
                      : 'No checkpoints anchored yet'}
                  </Badge>
                  {finalityTimeline?.latestCheckpointSha384 && (
                    <span className="font-mono text-ds-muted-foreground">
                      Head: {shortDigest(finalityTimeline.latestCheckpointSha384)}
                    </span>
                  )}
                </div>
              </div>
              {finalityTimeline && finalityTimeline.checkpoints.length > 0 ? (
                <ul className="space-y-1.5">
                  {finalityTimeline.checkpoints.map((cp) => (
                    <li
                      key={`${cp.epoch}-${cp.checkpointSha384}`}
                      className="flex flex-wrap items-center justify-between gap-2 rounded border border-ds-border/60 bg-ds-background px-2.5 py-1.5"
                    >
                      <div className="flex flex-wrap items-center gap-1.5">
                        <Badge variant="success">epoch #{cp.epoch}</Badge>
                        <span className="font-mono">
                          seq {cp.startSequence}..={cp.endSequence}
                        </span>
                        {cp.verifiedFamilies.map((fam) => (
                          <Badge key={fam} variant="accent">
                            {fam}
                          </Badge>
                        ))}
                      </div>
                      <span className="font-mono text-ds-muted-foreground">
                        SHA-384: {shortDigest(cp.checkpointSha384)} · {cp.verifiedWitnesses.length}/
                        {cp.quorumThreshold} witnesses
                      </span>
                    </li>
                  ))}
                </ul>
              ) : (
                <p className="text-ds-muted-foreground">
                  Verify and anchor a dual-family (<code>ML-DSA-87</code> +{' '}
                  <code>LMS-SHA256</code> / <code>SLH-DSA-SHA2-128s</code>) checkpoint to establish
                  an irreversible hard-finality watermark for this store.
                </p>
              )}
            </div>
          </>
        ) : activeTab === 'cnsa2-payload' ? (
          <>
            <div className="space-y-2">
              <label
                htmlFor="pqc-kem-payload-json"
                className="block text-xs font-medium text-ds-muted-foreground"
              >
                CNSA 2.0 Encrypted Payload Envelope or Conformance Vector JSON (
                <code>ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM</code>)
              </label>
              <textarea
                id="pqc-kem-payload-json"
                rows={5}
                value={kemPayloadJson}
                onChange={(event) => setKemPayloadJson(event.target.value)}
                placeholder='Paste a payload_encrypted JSON object or bindings/test-vectors/cnsa2-mlkem1024-payload-v1.json…'
                className="w-full rounded-lg border border-ds-border bg-ds-background p-2.5 font-mono text-xs"
              />
            </div>

            <div className="space-y-2">
              <label
                htmlFor="pqc-kem-seed-hex"
                className="block text-xs font-medium text-ds-muted-foreground"
              >
                Optional 64-Byte ML-KEM-1024 Recipient Seed (128 hex chars — enables native/WASM
                decryption; never persisted)
              </label>
              <input
                id="pqc-kem-seed-hex"
                type="password"
                autoComplete="off"
                value={kemSeedHex}
                onChange={(event) => setKemSeedHex(event.target.value)}
                placeholder="Optional 128-hex ML-KEM-1024 seed (auto-read from conformance vectors)"
                className="w-full rounded-lg border border-ds-border bg-ds-background px-2.5 py-1.5 font-mono text-xs"
              />
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <Button
                size="sm"
                disabled={!kemPayloadJson.trim() || verifyingKem}
                onClick={() => void handleVerifyCnsa2Payload()}
              >
                <ShieldCheckIcon className="mr-1.5 h-4 w-4" aria-hidden="true" />
                {verifyingKem ? 'Inspecting…' : 'Inspect CNSA 2.0 payload'}
              </Button>
              {kemError && <span className="text-xs text-ds-status-error">{kemError}</span>}
            </div>

            {kemResult && (
              <div
                role="status"
                className="space-y-2 rounded-lg border border-ds-border bg-ds-muted/20 p-3 text-xs"
              >
                <div className="flex flex-wrap items-center gap-2">
                  <Badge variant={kemResult.valid ? 'success' : 'danger'}>
                    {kemResult.valid ? 'CNSA 2.0 Envelope Valid' : 'Envelope Rejected'}
                  </Badge>
                  {kemResult.kem && <Badge variant="accent">{kemResult.kem}</Badge>}
                  {kemResult.kdf && <Badge variant="accent">{kemResult.kdf}</Badge>}
                  {kemResult.aead && <Badge variant="accent">{kemResult.aead}</Badge>}
                  <Badge variant={kemResult.decrypted ? 'success' : 'accent'}>
                    {kemResult.decrypted
                      ? `Decrypted (${kemResult.verifierEngine})`
                      : `Structural (${kemResult.verifierEngine})`}
                  </Badge>
                </div>
                <p className="font-mono text-ds-muted-foreground">
                  Recipients: {kemResult.recipientCount} · Profile: {kemResult.profile ?? '—'} ·
                  VES AAD: {shortDigest(kemResult.aadHex)}
                </p>
                {kemResult.errors.length > 0 && (
                  <ul className="list-disc space-y-0.5 pl-4 text-ds-status-error">
                    {kemResult.errors.map((errMsg, idx) => (
                      <li key={`${idx}-${errMsg}`}>{errMsg}</li>
                    ))}
                  </ul>
                )}
              </div>
            )}
          </>
        ) : null}
      </CardContent>
    </Card>
  );
}
