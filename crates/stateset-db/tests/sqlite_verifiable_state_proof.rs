#![cfg(feature = "sqlite")]

use rust_decimal_macros::dec;
use stateset_core::{
    CreateCustomer, CreateInventoryItem, CreateOrder, CreateOrderItem, CurrencyCode,
    CustomerRepository, InventoryRepository, OrderRepository, ProductId,
};
use stateset_db::SqliteDatabase;
use stateset_db::kernel::{
    STATE_PROOF_HASH_ALGORITHM, STATE_PROOF_SCHEMA_VERSION, verify_state_proof_offline,
};

#[test]
fn sqlite_store_exports_offline_verifiable_sha384_state_proof_and_detects_tamper() {
    let db = SqliteDatabase::in_memory().expect("in-memory db");

    // Empty store proof verifies cleanly.
    let empty_proof = db.export_verifiable_state_proof(Some("store:empty")).expect("empty proof");
    assert_eq!(empty_proof.schema_version, STATE_PROOF_SCHEMA_VERSION);
    assert_eq!(empty_proof.hash_algorithm, STATE_PROOF_HASH_ALGORITHM);
    assert_eq!(empty_proof.merkle_root_sha384.len(), 96);
    assert!(verify_state_proof_offline(&empty_proof).valid);

    // Populate customer, inventory, and an order.
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: "auditor@example.com".into(),
            first_name: "Ada".into(),
            last_name: "Auditor".into(),
            ..Default::default()
        })
        .expect("customer");
    db.inventory()
        .create_item(CreateInventoryItem {
            sku: "SKU-PROOF-1".into(),
            name: "Proof Widget".into(),
            initial_quantity: Some(dec!(42)),
            ..Default::default()
        })
        .expect("inventory");
    db.orders()
        .create(CreateOrder {
            customer_id: customer.id,
            currency: Some(CurrencyCode::USD),
            items: vec![CreateOrderItem {
                product_id: ProductId::new(),
                variant_id: None,
                sku: "SKU-PROOF-1".into(),
                name: "Proof Widget".into(),
                quantity: 2,
                unit_price: dec!(50.00),
                discount: None,
                tax_amount: None,
            }],
            ..Default::default()
        })
        .expect("order");

    let populated =
        db.export_verifiable_state_proof(Some("store:prod-1")).expect("populated proof");
    assert_ne!(populated.merkle_root_sha384, empty_proof.merkle_root_sha384);
    assert_eq!(populated.leaves.len(), 4);

    // Serialize to JSON and verify completely offline without DB handle.
    let wire_json = serde_json::to_string(&populated).expect("serialize");
    drop(db);
    let parsed: stateset_db::kernel::VerifiableStateProof =
        serde_json::from_str(&wire_json).expect("deserialize");
    let check = verify_state_proof_offline(&parsed);
    assert!(check.valid, "expected valid offline proof, got errors: {:?}", check.errors);

    // Tampering with inventory quantity must fail offline verification.
    let mut tampered = parsed;
    if let Some(inv) = tampered.leaves.iter_mut().find(|l| l.domain == "inventory_on_hand") {
        inv.summary = serde_json::json!({ "on_hand_by_sku": { "SKU-PROOF-1": "9999" } });
    }
    let tampered_check = verify_state_proof_offline(&tampered);
    assert!(!tampered_check.valid);
    assert!(tampered_check.errors.iter().any(|e| e.contains("checksum mismatch")));
}

#[test]
fn rust_and_node_share_byte_identical_cnsa2_state_proof_conformance_vector() {
    let vector_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../bindings/test-vectors/state-proof-cnsa2-v1.json");
    let raw = std::fs::read_to_string(&vector_path).expect("read conformance vector");
    let proof: stateset_db::kernel::VerifiableStateProof =
        serde_json::from_str(&raw).expect("parse conformance vector");
    let check = verify_state_proof_offline(&proof);
    assert!(
        check.valid,
        "Rust verifier must accept golden Node-generated CNSA 2.0 state proof vector byte-for-byte; errors={:?}",
        check.errors
    );
    assert_eq!(check.actual_root, proof.merkle_root_sha384);
}

#[test]
fn rust_and_node_share_byte_identical_ed25519_signed_state_proof_vector() {
    #[derive(serde::Deserialize)]
    struct Vector {
        public_key_hex: String,
        signed_state_proof: stateset_db::kernel::SignedStateProof,
    }

    let vector_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../bindings/test-vectors/signed-state-proof-ed25519-v1.json");
    let raw = std::fs::read_to_string(&vector_path).expect("read signed vector");
    let vector: Vector = serde_json::from_str(&raw).expect("parse signed vector");
    let pk_bytes: [u8; 32] =
        hex::decode(&vector.public_key_hex).expect("pk hex").try_into().expect("32-byte pubkey");
    let vk = ed25519_dalek::VerifyingKey::from_bytes(&pk_bytes).expect("verifying key");

    let check =
        stateset_db::kernel::verify_signed_state_proof_ed25519(&vector.signed_state_proof, &vk);
    assert!(
        check.valid,
        "Rust verifier must accept golden Node-signed Ed25519 state proof vector byte-for-byte; errors={:?}",
        check.errors
    );
    assert_eq!(check.actual_root, vector.signed_state_proof.proof.merkle_root_sha384);

    // Also verify Rust deterministic signing produces the exact same signature_hex
    let sk = ed25519_dalek::SigningKey::from_bytes(&[0x42u8; 32]);
    let rust_signed = stateset_db::kernel::sign_state_proof_ed25519_at(
        vector.signed_state_proof.proof.clone(),
        vector.signed_state_proof.signer_id.clone(),
        &sk,
        vector.signed_state_proof.signed_at,
    )
    .expect("rust sign");
    assert_eq!(rust_signed.signature_hex, vector.signed_state_proof.signature_hex);
}

#[test]
fn rust_and_node_share_byte_identical_2_of_3_quorum_state_proof_vector() {
    #[derive(serde::Deserialize)]
    struct QuorumVector {
        required_threshold: usize,
        trusted_keys: std::collections::BTreeMap<String, String>,
        quorum_state_proof: stateset_db::kernel::QuorumSignedStateProof,
    }

    let vector_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../bindings/test-vectors/quorum-state-proof-ed25519-v1.json");
    let raw = std::fs::read_to_string(&vector_path).expect("read quorum vector");
    let vector: QuorumVector = serde_json::from_str(&raw).expect("parse quorum vector");

    let check = stateset_db::kernel::verify_quorum_signed_state_proof_ed25519_hex(
        &vector.quorum_state_proof,
        &vector.trusted_keys,
        vector.required_threshold,
    )
    .expect("verify quorum vector");
    assert!(
        check.valid,
        "Rust verifier must accept golden 2-of-3 quorum vector byte-for-byte; errors={:?}",
        check.errors
    );
    assert_eq!(check.valid_signers, vec!["cfo@stateset.example", "auditor@stateset.example"]);
}
