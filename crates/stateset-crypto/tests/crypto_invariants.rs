//! Deterministic seeded property & invariant tests for `stateset-crypto`.
//!
//! Covers RFC 8785 JCS canonicalization, domain-separated payload hashing,
//! Merkle root sensitivity, and strict Ed25519 signature verification across
//! hundreds of pseudo-randomly generated inputs with zero external test deps.

use serde_json::{Map, Value, json};
use stateset_crypto::canonicalize::canonicalize_json;
use stateset_crypto::hash::compute_payload_plain_hash;
use stateset_crypto::merkle::{compute_merkle_root, compute_node_hash, compute_pad_leaf};
use stateset_crypto::sign::{sign_event_hash, verify_event_signature};

/// Minimal deterministic `SplitMix64` PRNG so property runs are 100% reproducible in CI.
struct Rng(u64);

impl Rng {
    const fn new(seed: u64) -> Self {
        Self(seed)
    }

    const fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    const fn next_usize(&mut self, bound: usize) -> usize {
        (self.next_u64() as usize) % bound
    }

    fn next_bytes_32(&mut self) -> [u8; 32] {
        let mut out = [0u8; 32];
        for chunk in out.chunks_exact_mut(8) {
            chunk.copy_from_slice(&self.next_u64().to_le_bytes());
        }
        out
    }

    fn shuffle<T>(&mut self, slice: &mut [T]) {
        for i in (1..slice.len()).rev() {
            let j = self.next_usize(i + 1);
            slice.swap(i, j);
        }
    }
}

fn gen_random_value(rng: &mut Rng, depth: usize) -> Value {
    if depth == 0 {
        return match rng.next_usize(4) {
            0 => Value::Null,
            1 => Value::Bool(rng.next_u64() & 1 == 0),
            2 => json!((rng.next_u64() % 100_000) as i64 - 50_000),
            _ => Value::String(format!("s-{:x}", rng.next_u64() & 0xffff)),
        };
    }

    match rng.next_usize(5) {
        0 => Value::Null,
        1 => Value::Bool(rng.next_u64() & 1 == 0),
        2 => {
            let len = rng.next_usize(5);
            Value::Array((0..len).map(|_| gen_random_value(rng, depth - 1)).collect())
        }
        3 => {
            let keys = [
                "alpha",
                "beta",
                "gamma",
                "delta",
                "\tctrl",
                "\"quote",
                "10",
                "2",
                "𐀀astral",
                "ﬁligature",
            ];
            let count = 1 + rng.next_usize(keys.len());
            let mut map = Map::new();
            for _ in 0..count {
                let k = keys[rng.next_usize(keys.len())].to_string();
                map.insert(k, gen_random_value(rng, depth - 1));
            }
            Value::Object(map)
        }
        _ => Value::String(format!("val-{:x}", rng.next_u64())),
    }
}

fn permute_object_keys(value: &Value, rng: &mut Rng) -> Value {
    match value {
        Value::Object(map) => {
            let mut entries: Vec<(String, Value)> =
                map.iter().map(|(k, v)| (k.clone(), permute_object_keys(v, rng))).collect();
            rng.shuffle(&mut entries);
            let mut out = Map::new();
            for (k, v) in entries {
                out.insert(k, v);
            }
            Value::Object(out)
        }
        Value::Array(items) => {
            Value::Array(items.iter().map(|v| permute_object_keys(v, rng)).collect())
        }
        other => other.clone(),
    }
}

#[test]
fn property_jcs_permutation_invariance_and_hash_determinism() {
    let mut rng = Rng::new(0x57a7_e5e7_0001);

    for _ in 0..200 {
        let original = gen_random_value(&mut rng, 3);
        let permuted = permute_object_keys(&original, &mut rng);

        let c1 = canonicalize_json(&original).expect("canonicalize original");
        let c2 = canonicalize_json(&permuted).expect("canonicalize permuted");
        assert_eq!(c1, c2, "RFC 8785 JCS must be invariant under object key permutations");

        // Re-parsing canonical JSON and re-canonicalizing must be idempotent.
        let reparsed: Value = serde_json::from_str(&c1).expect("canonical JSON must be valid JSON");
        assert_eq!(canonicalize_json(&reparsed).expect("re-canonicalize"), c1);

        // Domain-separated payload hash inherits permutation invariance & salt sensitivity.
        let h1 = compute_payload_plain_hash(&original, None).expect("hash original");
        let h2 = compute_payload_plain_hash(&permuted, None).expect("hash permuted");
        assert_eq!(h1, h2);

        let salt = [0x42u8; 16];
        let h_salted = compute_payload_plain_hash(&original, Some(&salt)).expect("hash salted");
        assert_ne!(h1, h_salted, "Salted domain hash must differ from unsalted hash");
    }

    // Negative zero must canonicalize identically to positive zero per RFC 8785 §3.2.2.3.
    assert_eq!(canonicalize_json(&json!(-0.0)).unwrap(), "0");
    assert_eq!(canonicalize_json(&json!(0.0)).unwrap(), "0");
}

#[test]
fn property_merkle_root_order_and_bit_tamper_sensitivity() {
    let mut rng = Rng::new(0x57a7_e5e7_0002);

    // Empty tree -> pad leaf; single leaf -> identity.
    assert_eq!(compute_merkle_root(&[]), compute_pad_leaf());
    let solo = rng.next_bytes_32();
    assert_eq!(compute_merkle_root(&[solo]), solo);

    // Non-power-of-two sizes up to 33 leaves.
    for count in 2..=33 {
        let leaves: Vec<[u8; 32]> = (0..count).map(|_| rng.next_bytes_32()).collect();
        let root = compute_merkle_root(&leaves);
        assert_eq!(root, compute_merkle_root(&leaves), "Merkle root must be deterministic");

        // Flip 1 bit in a random leaf -> root MUST change.
        let mut tampered = leaves.clone();
        let idx = rng.next_usize(count);
        let byte_idx = rng.next_usize(32);
        tampered[idx][byte_idx] ^= 0x01;
        assert_ne!(
            compute_merkle_root(&tampered),
            root,
            "1-bit tamper at leaf {idx} (n={count}) must change Merkle root"
        );

        // Swapping two distinct adjacent leaves -> root MUST change.
        let mut swapped = leaves.clone();
        swapped.swap(0, 1);
        if leaves[0] != leaves[1] {
            assert_ne!(
                compute_merkle_root(&swapped),
                root,
                "Leaf ordering change (n={count}) must change Merkle root"
            );
        }
    }

    // Direct 2-leaf root matches compute_node_hash(left, right).
    let a = rng.next_bytes_32();
    let b = rng.next_bytes_32();
    assert_eq!(compute_merkle_root(&[a, b]), compute_node_hash(&a, &b));
}

#[test]
fn property_ed25519_strict_sign_verify_and_tamper_rejection() {
    let mut rng = Rng::new(0x57a7_e5e7_0003);

    for _ in 0..50 {
        let seed = rng.next_bytes_32();
        let signing_key = ed25519_dalek::SigningKey::from_bytes(&seed);
        let pubkey = signing_key.verifying_key().to_bytes();

        let other_seed = rng.next_bytes_32();
        let other_pubkey =
            ed25519_dalek::SigningKey::from_bytes(&other_seed).verifying_key().to_bytes();

        let msg_hash = rng.next_bytes_32();
        let sig = sign_event_hash(&msg_hash, &seed).expect("sign event hash");

        assert!(verify_event_signature(&msg_hash, &sig, &pubkey));

        // Wrong public key must fail.
        if other_pubkey != pubkey {
            assert!(!verify_event_signature(&msg_hash, &sig, &other_pubkey));
        }

        // 1-bit message tamper must fail.
        let mut bad_msg = msg_hash;
        bad_msg[rng.next_usize(32)] ^= 0x80;
        assert!(!verify_event_signature(&bad_msg, &sig, &pubkey));

        // 1-bit signature tamper must fail.
        let mut bad_sig = sig;
        bad_sig[rng.next_usize(64)] ^= 0x01;
        assert!(!verify_event_signature(&msg_hash, &bad_sig, &pubkey));
    }
}
