use std::path::PathBuf;

fn main() {
    let crate_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let out_dir = PathBuf::from(&crate_dir).join("Sources/StateSetC/include");

    std::fs::create_dir_all(&out_dir).expect("create Swift C include directory");
    std::fs::write(
        out_dir.join("stateset.h"),
        r#"#ifndef STATESET_H
#define STATESET_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef void *StateSetHandle;

StateSetHandle stateset_commerce_new(const char *db_path);
void stateset_commerce_free(StateSetHandle handle);
void stateset_string_free(char *s);
char *stateset_get_last_error(void);

/*
 * Cross-binding crypto primitives.
 *
 * Declarations for the C-FFI exports defined in `bindings/swift/src/lib.rs`,
 * which delegate to the `stateset-crypto` Rust crate. Signatures must stay
 * byte-for-byte in sync with the Rust side.
 */

/*
 * JCS-canonicalize (RFC 8785) a NUL-terminated JSON string. On success
 * writes a heap buffer pointer to `out_ptr` and its length to `out_len`;
 * release the buffer with `stateset_crypto_free_buffer`. Returns 0 on
 * success; -1 on null/invalid input; -2 on canonicalization error.
 */
int stateset_crypto_jcs_canonicalize(const char *json_in,
                                     uint8_t **out_ptr,
                                     size_t *out_len);

/*
 * Free a buffer returned by `stateset_crypto_jcs_canonicalize`.
 * `ptr` must come from `stateset_crypto_jcs_canonicalize`; `len` must match.
 */
void stateset_crypto_free_buffer(uint8_t *ptr, size_t len);

/*
 * Compute the VES v1.0 payload-plain hash for a JSON payload. Writes 32
 * bytes into `out_buf32`. `salt_in` may be NULL; if non-NULL, `salt_len`
 * must be 16. Returns 0 on success; -1/-2 on errors.
 */
int stateset_crypto_payload_plain_hash(const char *json_in,
                                       const uint8_t *salt_in,
                                       size_t salt_len,
                                       uint8_t *out_buf32);

/*
 * Compute the merkle root of `leaf_count` 32-byte leaves stored
 * contiguously in `leaves_in` (may be NULL when `leaf_count == 0`, which
 * yields the empty-tree sentinel). Writes 32 bytes into `out_buf32`.
 * Returns 0 on success; -1 on invalid input.
 */
int stateset_crypto_merkle_root(const uint8_t *leaves_in,
                                size_t leaf_count,
                                uint8_t *out_buf32);

/*
 * Governed Trust Kernel & Host Effects
 */
char *stateset_execute_kernel_command(StateSetHandle handle,
                                      const char *command_json,
                                      const char *policy_json);

char *stateset_begin_kernel_host_effect(StateSetHandle handle,
                                        const char *command_json,
                                        const char *policy_json);

char *stateset_finish_kernel_host_effect(StateSetHandle handle,
                                         const char *command_json,
                                         const char *policy_json,
                                         const char *confirmation_json);

char *stateset_reconcile_kernel_host_effect(StateSetHandle handle,
                                            const char *command_json,
                                            const char *policy_json);

char *stateset_kernel_audit_export_state_proof(StateSetHandle handle,
                                               const char *store_id);

char *stateset_kernel_audit_export_signed_state_proof(StateSetHandle handle,
                                                      const char *signer_id,
                                                      const char *signing_key_seed_hex,
                                                      const char *store_id);

char *stateset_kernel_audit_export_signed_state_proof_mldsa87(StateSetHandle handle,
                                                              const char *signer_id,
                                                              const char *mldsa87_seed_hex,
                                                              const char *store_id);

char *stateset_kernel_audit_export_signed_state_proof_mldsa87_sha384(StateSetHandle handle,
                                                                     const char *signer_id,
                                                                     const char *mldsa87_seed_hex,
                                                                     const char *store_id);

char *stateset_kernel_audit_export_signed_state_proof_hybrid_sha384(StateSetHandle handle,
                                                                    const char *signer_id,
                                                                    const char *ed25519_seed_hex,
                                                                    const char *mldsa87_seed_hex,
                                                                    const char *store_id);

char *stateset_kernel_audit_verify_state_proof(const char *proof_json);

char *stateset_kernel_audit_verify_signed_state_proof(const char *signed_json,
                                                      const char *public_key_hex);

char *stateset_kernel_audit_verify_signed_state_proof_mldsa87(const char *signed_json,
                                                              const char *mldsa87_public_key_hex);

char *stateset_kernel_audit_verify_signed_state_proof_mldsa87_with_policy(
    const char *signed_json,
    const char *mldsa87_public_key_hex,
    const char *policy);

char *stateset_kernel_audit_verify_signed_state_proof_hybrid_with_policy(
    const char *signed_json,
    const char *ed25519_public_key_hex,
    const char *mldsa87_public_key_hex,
    const char *policy);

char *stateset_kernel_audit_verify_quorum_state_proof(const char *quorum_json,
                                                      const char *trusted_keys_json,
                                                      size_t required_threshold);

char *stateset_kernel_audit_verify_quorum_state_proof_with_policy(
    const char *quorum_json,
    const char *trusted_pqc_keys_json,
    size_t required_threshold,
    const char *policy);

char *stateset_kernel_audit_verify_pq_finality_checkpoint(
    const char *checkpoint_json,
    const char *policy_json);

char *stateset_kernel_audit_anchor_pq_finality_checkpoint(
    StateSetHandle handle,
    const char *checkpoint_json,
    const char *policy_json,
    const char *expected_checkpoint_sha384,
    int strict_cnsa2);

char *stateset_kernel_audit_list_pq_finality_checkpoints(
    StateSetHandle handle,
    int limit);

char *stateset_kernel_audit_generate_mlkem1024_keypair(uint32_t kid);

char *stateset_kernel_audit_encrypt_payload_cnsa2(
    const char *payload_json,
    const char *aad_params_json,
    const char *recipients_json);

char *stateset_kernel_audit_decrypt_payload_cnsa2(
    const char *payload_encrypted_json,
    const char *aad_hex,
    uint32_t recipient_kid,
    const char *pq_seed_hex,
    const char *expected_plain_hash_hex);

#ifdef __cplusplus
}
#endif

#endif
"#,
    )
    .expect("write Swift C header");

    println!("cargo:rerun-if-changed=src/lib.rs");
}
