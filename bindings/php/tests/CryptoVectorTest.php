<?php

declare(strict_types=1);

use PHPUnit\Framework\TestCase;
use StateSet\Crypto;

/**
 * Cross-binding compatibility test for the PHP (ext-php-rs) binding.
 *
 * Reads the language-neutral corpus at `bindings/test-vectors/v1.json` and
 * asserts the PHP binding produces byte-equal hex digests to Rust ground
 * truth for every entry. Counterparts: Rust
 * (`crates/stateset-crypto/tests/cross_binding_vectors.rs`), Node, Python,
 * Go, WASM, Java, Kotlin, .NET, Swift, Ruby.
 *
 * Requires the native `stateset_embedded` extension to be loaded
 * (php -d extension=...). When the extension is not loaded, this test is
 * skipped — the autoloaded stub class would throw
 * `Error: cannot call abstract method`.
 */
class CryptoVectorTest extends TestCase
{
    /**
     * The corpus is at workspace-root `bindings/test-vectors/v1.json`;
     * phpunit runs from `bindings/php/`, so corpus is at
     * `../test-vectors/v1.json`.
     */
    private const CORPUS_PATH = __DIR__ . '/../../test-vectors/v1.json';

    protected function setUp(): void
    {
        // ext-php-rs registers the module under the package name; accept the
        // known variants so the test runs (not silently skips) when the native
        // extension is actually loaded.
        $loaded = extension_loaded('stateset-embedded-php')
            || extension_loaded('stateset_embedded_php')
            || extension_loaded('stateset_embedded');
        if (!$loaded) {
            $this->markTestSkipped(
                'stateset-embedded-php extension not loaded; run with ' .
                'php -d extension=$PWD/target/release/libstateset_embedded.so'
            );
        }
    }

    // Decode with assoc=false (objects as stdClass) so an empty JSON object `{}`
    // round-trips as `{}` rather than collapsing to a PHP `[]` — re-encoding it
    // with assoc arrays would canonicalize the wrong shape and break the digests.
    private function loadCorpus(): \stdClass
    {
        $raw = file_get_contents(self::CORPUS_PATH);
        $this->assertNotFalse($raw, 'corpus must be readable');
        $parsed = json_decode($raw, false, 512, JSON_THROW_ON_ERROR);
        $this->assertSame(1, $parsed->version, 'corpus version must be 1');
        return $parsed;
    }

    public function testCorpusIsPresentAndVersionOne(): void
    {
        $corpus = $this->loadCorpus();
        $this->assertIsArray($corpus->categories->canonical_json);
        $this->assertIsArray($corpus->categories->payload_plain_hash);
        $this->assertIsArray($corpus->categories->merkle_root);
    }

    public function testCanonicalJsonVectorsMatchGroundTruth(): void
    {
        $corpus = $this->loadCorpus();
        foreach ($corpus->categories->canonical_json as $v) {
            $input = json_encode($v->input, JSON_THROW_ON_ERROR);
            $canonical = Crypto::jcsCanonicalize($input);
            $digest = hash('sha256', $canonical);
            $this->assertSame(
                $v->expected_hex,
                $digest,
                "canonical_json/{$v->id}: SHA-256(jcs(input)) mismatch",
            );
        }
    }

    public function testPayloadPlainHashVectorsMatchGroundTruth(): void
    {
        $corpus = $this->loadCorpus();
        foreach ($corpus->categories->payload_plain_hash as $v) {
            $input = json_encode($v->input, JSON_THROW_ON_ERROR);
            $salt = isset($v->salt_hex) ? hex2bin($v->salt_hex) : null;
            $digest = Crypto::payloadPlainHash($input, $salt);
            $this->assertSame(
                $v->expected_hex,
                bin2hex($digest),
                "payload_plain_hash/{$v->id}: digest mismatch",
            );
        }
    }

    public function testMerkleRootVectorsMatchGroundTruth(): void
    {
        $corpus = $this->loadCorpus();
        foreach ($corpus->categories->merkle_root as $v) {
            $leaves = array_map('hex2bin', $v->leaves_hex);
            $root = Crypto::merkleRoot($leaves);
            $this->assertSame(
                $v->expected_hex,
                bin2hex($root),
                "merkle_root/{$v->id}: root mismatch",
            );
        }
    }

    public function testCnsa2StateProofAndSignedVectorsVerifyOffline(): void
    {
        $vectorsDir = __DIR__ . '/../../test-vectors';

        $proofRaw = file_get_contents($vectorsDir . '/state-proof-cnsa2-v1.json');
        $this->assertNotFalse($proofRaw);
        $report = json_decode(Crypto::verifyStateProof($proofRaw), true, 512, JSON_THROW_ON_ERROR);
        $this->assertTrue($report['valid'], 'golden state proof must verify');
        $this->assertSame(96, strlen($report['actual_root']));

        $tampered = json_decode($proofRaw, true, 512, JSON_THROW_ON_ERROR);
        $tampered['leaves'][3]['summary']['totals_by_currency']['USD'] = '999.00';
        $bad = json_decode(
            Crypto::verifyStateProof(json_encode($tampered, JSON_THROW_ON_ERROR)),
            true,
            512,
            JSON_THROW_ON_ERROR,
        );
        $this->assertFalse($bad['valid']);

        $signedVec = json_decode(
            (string) file_get_contents($vectorsDir . '/signed-state-proof-ed25519-v1.json'),
            true,
            512,
            JSON_THROW_ON_ERROR,
        );
        $signedJson = json_encode($signedVec['signed_state_proof'], JSON_THROW_ON_ERROR);
        $sigOk = json_decode(
            Crypto::verifySignedStateProof($signedJson, $signedVec['public_key_hex']),
            true,
            512,
            JSON_THROW_ON_ERROR,
        );
        $this->assertTrue($sigOk['valid']);

        $sigBad = json_decode(
            Crypto::verifySignedStateProof($signedJson, str_repeat('00', 32)),
            true,
            512,
            JSON_THROW_ON_ERROR,
        );
        $this->assertFalse($sigBad['valid']);
    }

    public function testClassicalAndPurePostQuantumCnsa2QuorumVectors(): void
    {
        $vectorsDir = __DIR__ . '/../../test-vectors';

        $edVec = json_decode(
            (string) file_get_contents($vectorsDir . '/quorum-state-proof-ed25519-v1.json'),
            true,
            512,
            JSON_THROW_ON_ERROR,
        );
        $edQuorumJson = json_encode($edVec['quorum_state_proof'], JSON_THROW_ON_ERROR);
        $edTrustedJson = json_encode($edVec['trusted_keys'], JSON_THROW_ON_ERROR);
        $edOk = json_decode(
            Crypto::verifyQuorumStateProof($edQuorumJson, $edTrustedJson, (int) $edVec['required_threshold']),
            true,
            512,
            JSON_THROW_ON_ERROR,
        );
        $this->assertTrue($edOk['valid']);
        $this->assertSame(['cfo@stateset.example', 'auditor@stateset.example'], $edOk['valid_signers']);

        $pqVec = json_decode(
            (string) file_get_contents($vectorsDir . '/quorum-state-proof-mldsa87-cnsa2-v1.json'),
            true,
            512,
            JSON_THROW_ON_ERROR,
        );
        $pqQuorumJson = json_encode($pqVec['quorum_state_proof'], JSON_THROW_ON_ERROR);
        $pqTrustedJson = json_encode($pqVec['trusted_pqc_keys'], JSON_THROW_ON_ERROR);
        $pqOk = json_decode(
            Crypto::verifyQuorumStateProofWithPolicy(
                $pqQuorumJson,
                $pqTrustedJson,
                (int) $pqVec['required_threshold'],
                (string) $pqVec['security_policy'],
            ),
            true,
            512,
            JSON_THROW_ON_ERROR,
        );
        $this->assertTrue($pqOk['valid']);
        $this->assertSame(['cfo@stateset.example', 'auditor@stateset.example'], $pqOk['valid_signers']);

        $pqShort = json_decode(
            Crypto::verifyQuorumStateProofWithPolicy($pqQuorumJson, $pqTrustedJson, 3, 'cnsa2_strict'),
            true,
            512,
            JSON_THROW_ON_ERROR,
        );
        $this->assertFalse($pqShort['valid']);

        // Classical Ed25519 quorum must fail under cnsa2_strict
        $edTrustedPqc = [];
        foreach ($edVec['trusted_keys'] as $signer => $pk) {
            $edTrustedPqc[$signer] = ['algorithm' => 'ed25519', 'public_key_hex' => $pk];
        }
        $strictReject = json_decode(
            Crypto::verifyQuorumStateProofWithPolicy(
                $edQuorumJson,
                json_encode($edTrustedPqc, JSON_THROW_ON_ERROR),
                2,
                'cnsa2_strict',
            ),
            true,
            512,
            JSON_THROW_ON_ERROR,
        );
        $this->assertFalse($strictReject['valid']);
    }

    public function testDualFamilyPqHardFinalityCheckpointVerifiesOffline(): void
    {
        $vectorsDir = __DIR__ . '/../../test-vectors';
        $vec = json_decode(
            (string) file_get_contents($vectorsDir . '/pq-finality-dual-family-v1.json'),
            true,
            512,
            JSON_THROW_ON_ERROR,
        );
        $verdict = json_decode(
            Crypto::verifyPqFinalityCheckpoint(
                json_encode($vec['checkpoint'], JSON_THROW_ON_ERROR),
                json_encode($vec['policy'], JSON_THROW_ON_ERROR),
            ),
            true,
            512,
            JSON_THROW_ON_ERROR,
        );
        $this->assertTrue($verdict['finalized']);
        $this->assertSame($vec['expected_checkpoint_sha384'], $verdict['checkpoint_sha384']);
        $this->assertSame(['hash-based', 'module-lattice'], $verdict['verified_families']);
    }

    public function testCnsa2MlKem1024PayloadVectorAndRoundtrip(): void
    {
        $vectorsDir = __DIR__ . '/../../test-vectors';
        $vec = json_decode(
            (string) file_get_contents($vectorsDir . '/cnsa2-mlkem1024-payload-v1.json'),
            true,
            512,
            JSON_THROW_ON_ERROR,
        );
        $dec = json_decode(
            Crypto::decryptPayloadCnsa2(
                json_encode($vec['payload_encrypted'], JSON_THROW_ON_ERROR),
                (string) $vec['expected_payload_aad_hex'],
                (int) $vec['recipient']['kid'],
                (string) $vec['recipient']['pq_seed_hex'],
                (string) $vec['expected_payload_plain_hash_hex'],
            ),
            true,
            512,
            JSON_THROW_ON_ERROR,
        );
        $this->assertSame($vec['plaintext_payload'], $dec);

        $kp = json_decode(Crypto::generateMlkem1024Keypair(72), true, 512, JSON_THROW_ON_ERROR);
        $this->assertSame('mlkem1024', $kp['algorithm']);
        $enc = json_decode(
            Crypto::encryptPayloadCnsa2(
                json_encode(['order_id' => 'ORD-PHP-1024', 'total' => '64.00'], JSON_THROW_ON_ERROR),
                json_encode($vec['aad_params'], JSON_THROW_ON_ERROR),
                json_encode(
                    [['kid' => 72, 'algorithm' => 'mlkem1024', 'pq_public_key_hex' => $kp['pq_public_key_hex']]],
                    JSON_THROW_ON_ERROR,
                ),
            ),
            true,
            512,
            JSON_THROW_ON_ERROR,
        );
        $this->assertSame('cnsa-2.0', $enc['profile']);
        $rt = json_decode(
            Crypto::decryptPayloadCnsa2(
                json_encode($enc['payload_encrypted'], JSON_THROW_ON_ERROR),
                (string) $enc['payload_aad_hex'],
                72,
                (string) $kp['pq_seed_hex'],
                (string) $enc['payload_plain_hash_hex'],
            ),
            true,
            512,
            JSON_THROW_ON_ERROR,
        );
        $this->assertSame('ORD-PHP-1024', $rt['order_id']);
    }
}
