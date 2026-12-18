# frozen_string_literal: true

# Cross-binding compatibility test for the Ruby (magnus) binding.
#
# Reads the language-neutral corpus at `bindings/test-vectors/v1.json` and
# asserts the Ruby binding produces byte-equal hex digests to Rust ground
# truth for every entry. Counterparts: Rust
# (`crates/stateset-crypto/tests/cross_binding_vectors.rs`), Node, Python,
# Go, WASM, Java, Kotlin, .NET, Swift.

require 'spec_helper'
require 'json'
require 'digest'

RSpec.describe StateSet::Crypto do
  # The corpus is at workspace-root `bindings/test-vectors/v1.json`;
  # rspec runs from `bindings/ruby/`, so corpus is at
  # `../test-vectors/v1.json`.
  CORPUS_PATH = File.expand_path('../../test-vectors/v1.json', __dir__)

  let(:corpus) do
    raw = File.read(CORPUS_PATH)
    parsed = JSON.parse(raw)
    expect(parsed['version']).to eq(1)
    parsed
  end

  it 'has the corpus available and at version 1' do
    expect(corpus['categories']).to be_a(Hash)
    expect(corpus['categories']['canonical_json']).to be_an(Array)
    expect(corpus['categories']['payload_plain_hash']).to be_an(Array)
    expect(corpus['categories']['merkle_root']).to be_an(Array)
  end

  it 'matches Rust ground truth for every canonical_json vector' do
    corpus['categories']['canonical_json'].each do |v|
      input = v['input'].to_json
      canonical = StateSet::Crypto.jcs_canonicalize(input)
      digest = Digest::SHA256.hexdigest(canonical)
      expect(digest).to eq(v['expected_hex']),
        "canonical_json/#{v['id']}: SHA-256(jcs(input)) mismatch"
    end
  end

  it 'matches Rust ground truth for every payload_plain_hash vector' do
    corpus['categories']['payload_plain_hash'].each do |v|
      input = v['input'].to_json
      salt = v['salt_hex'] ? [v['salt_hex']].pack('H*') : nil
      digest = StateSet::Crypto.payload_plain_hash(input, salt)
      expect(digest.unpack1('H*')).to eq(v['expected_hex']),
        "payload_plain_hash/#{v['id']}: digest mismatch"
    end
  end

  it 'matches Rust ground truth for every merkle_root vector' do
    corpus['categories']['merkle_root'].each do |v|
      leaves = v['leaves_hex'].map { |h| [h].pack('H*') }
      root = StateSet::Crypto.merkle_root(leaves)
      expect(root.unpack1('H*')).to eq(v['expected_hex']),
        "merkle_root/#{v['id']}: root mismatch"
    end
  end

  context 'CNSA 2.0 state proof and post-quantum quorum vectors' do
    let(:vectors_dir) { File.expand_path('../../test-vectors', __dir__) }

    it 'verifies state-proof-cnsa2-v1 and detects leaf tampering' do
      raw = File.read(File.join(vectors_dir, 'state-proof-cnsa2-v1.json'))
      report = JSON.parse(StateSet::Crypto.verify_state_proof(raw))
      expect(report['valid']).to be(true), "unexpected errors: #{report['errors']}"
      expect(report['actual_root'].length).to eq(96)

      tampered = JSON.parse(raw)
      tampered['leaves'][3]['summary']['totals_by_currency']['USD'] = '999.00'
      bad = JSON.parse(StateSet::Crypto.verify_state_proof(tampered.to_json))
      expect(bad['valid']).to be(false)
    end

    it 'verifies signed-state-proof-ed25519-v1 and rejects wrong keys' do
      vec = JSON.parse(File.read(File.join(vectors_dir, 'signed-state-proof-ed25519-v1.json')))
      signed_json = vec['signed_state_proof'].to_json

      ok = JSON.parse(StateSet::Crypto.verify_signed_state_proof(signed_json, vec['public_key_hex']))
      expect(ok['valid']).to be(true), "unexpected errors: #{ok['errors']}"

      bad = JSON.parse(StateSet::Crypto.verify_signed_state_proof(signed_json, '00' * 32))
      expect(bad['valid']).to be(false)
    end

    it 'verifies quorum-state-proof-ed25519-v1 and enforces threshold' do
      vec = JSON.parse(File.read(File.join(vectors_dir, 'quorum-state-proof-ed25519-v1.json')))
      quorum_json = vec['quorum_state_proof'].to_json
      trusted_json = vec['trusted_keys'].to_json

      ok = JSON.parse(
        StateSet::Crypto.verify_quorum_state_proof(quorum_json, trusted_json, vec['required_threshold'])
      )
      expect(ok['valid']).to be(true), "unexpected errors: #{ok['errors']}"
      expect(ok['valid_signers']).to eq(['cfo@stateset.example', 'auditor@stateset.example'])

      short = JSON.parse(StateSet::Crypto.verify_quorum_state_proof(quorum_json, trusted_json, 3))
      expect(short['valid']).to be(false)
    end

    it 'verifies pure CNSA 2.0 Level 5 ML-DSA-87 2-of-3 quorum under cnsa2_strict' do
      vec = JSON.parse(
        File.read(File.join(vectors_dir, 'quorum-state-proof-mldsa87-cnsa2-v1.json'))
      )
      quorum_json = vec['quorum_state_proof'].to_json
      trusted_json = vec['trusted_pqc_keys'].to_json

      ok = JSON.parse(
        StateSet::Crypto.verify_quorum_state_proof_with_policy(
          quorum_json,
          trusted_json,
          vec['required_threshold'],
          vec['security_policy']
        )
      )
      expect(ok['valid']).to be(true), "unexpected errors: #{ok['errors']}"
      expect(ok['valid_signers']).to eq(['cfo@stateset.example', 'auditor@stateset.example'])

      short = JSON.parse(
        StateSet::Crypto.verify_quorum_state_proof_with_policy(
          quorum_json,
          trusted_json,
          3,
          'cnsa2_strict'
        )
      )
      expect(short['valid']).to be(false)

      # Classical Ed25519 quorum must fail under cnsa2_strict
      ed_vec = JSON.parse(File.read(File.join(vectors_dir, 'quorum-state-proof-ed25519-v1.json')))
      ed_trusted_pqc = ed_vec['trusted_keys'].transform_values do |pk|
        { 'algorithm' => 'ed25519', 'public_key_hex' => pk }
      end
      rejected = JSON.parse(
        StateSet::Crypto.verify_quorum_state_proof_with_policy(
          ed_vec['quorum_state_proof'].to_json,
          ed_trusted_pqc.to_json,
          2,
          'cnsa2_strict'
        )
      )
      expect(rejected['valid']).to be(false)
    end

    it 'round-trips full 48-byte SHA-384 ML-DSA-87 and hybrid signing under cnsa2_strict' do
      proof_json = File.read(File.join(vectors_dir, 'state-proof-cnsa2-v1.json'))
      pq_seed = '55' * 32
      ed_seed = '77' * 32
      ts = '2026-12-15T00:25:00Z'

      pq_env = JSON.parse(
        StateSet::Crypto.sign_state_proof_mldsa87_sha384(proof_json, 'ruby:cnsa2-node', pq_seed, ts)
      )
      expect(pq_env['signed_state_proof']['signature_algorithm']).to eq('mldsa87-sha384')
      pq_ok = JSON.parse(
        StateSet::Crypto.verify_signed_state_proof_mldsa87_with_policy(
          pq_env['signed_state_proof'].to_json,
          pq_env['public_key_hex'],
          'cnsa2_strict'
        )
      )
      expect(pq_ok['valid']).to be(true), "unexpected errors: #{pq_ok['errors']}"

      hyb_env = JSON.parse(
        StateSet::Crypto.sign_state_proof_hybrid_sha384(
          proof_json,
          'ruby:hybrid-node',
          ed_seed,
          pq_seed,
          ts
        )
      )
      expect(hyb_env['signed_state_proof']['signature_algorithm']).to eq('ed25519+mldsa87-sha384')
      hyb_ok = JSON.parse(
        StateSet::Crypto.verify_signed_state_proof_hybrid_with_policy(
          hyb_env['signed_state_proof'].to_json,
          hyb_env['ed25519_public_key_hex'],
          hyb_env['mldsa87_public_key_hex'],
          'cnsa2_strict'
        )
      )
      expect(hyb_ok['valid']).to be(true), "unexpected errors: #{hyb_ok['errors']}"
    end

    it 'verifies dual-family PQ hard-finality checkpoint (ML-DSA-87 + LMS-SHA256) offline' do
      vec = JSON.parse(File.read(File.join(vectors_dir, 'pq-finality-dual-family-v1.json')))
      verdict = JSON.parse(
        StateSet::Crypto.verify_pq_finality_checkpoint(
          vec['checkpoint'].to_json,
          vec['policy'].to_json
        )
      )
      expect(verdict['finalized']).to be(true), "unexpected errors: #{verdict['errors']}"
      expect(verdict['checkpoint_sha384']).to eq(vec['expected_checkpoint_sha384'])
      expect(verdict['verified_families']).to eq(['hash-based', 'module-lattice'])
    end

    it 'decrypts shared CNSA 2.0 ML-KEM-1024 golden vector and round-trips live encryption' do
      vec = JSON.parse(File.read(File.join(vectors_dir, 'cnsa2-mlkem1024-payload-v1.json')))
      dec = JSON.parse(
        StateSet::Crypto.decrypt_payload_cnsa2(
          vec['payload_encrypted'].to_json,
          vec['expected_payload_aad_hex'],
          vec['recipient']['kid'],
          vec['recipient']['pq_seed_hex'],
          vec['expected_payload_plain_hash_hex']
        )
      )
      expect(dec).to eq(vec['plaintext_payload'])

      kp = JSON.parse(StateSet::Crypto.generate_mlkem1024_keypair(71))
      expect(kp['algorithm']).to eq('mlkem1024')
      enc = JSON.parse(
        StateSet::Crypto.encrypt_payload_cnsa2(
          { 'order_id' => 'ORD-RUBY-1024', 'total' => '55.00' }.to_json,
          vec['aad_params'].to_json,
          [{ 'kid' => 71, 'algorithm' => 'mlkem1024', 'pq_public_key_hex' => kp['pq_public_key_hex'] }].to_json
        )
      )
      expect(enc['profile']).to eq('cnsa-2.0')
      rt = JSON.parse(
        StateSet::Crypto.decrypt_payload_cnsa2(
          enc['payload_encrypted'].to_json,
          enc['payload_aad_hex'],
          71,
          kp['pq_seed_hex'],
          enc['payload_plain_hash_hex']
        )
      )
      expect(rt['order_id']).to eq('ORD-RUBY-1024')
    end
  end
end
