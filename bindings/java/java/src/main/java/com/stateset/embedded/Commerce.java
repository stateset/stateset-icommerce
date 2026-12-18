package com.stateset.embedded;

/**
 * StateSet Embedded Commerce - Main entry point.
 *
 * <p>Provides a complete commerce API with embedded SQLite storage.
 * All operations are performed locally without network calls.
 *
 * <p>Example usage:
 * <pre>{@code
 * Commerce commerce = new Commerce("store.db");
 *
 * Customer customer = commerce.customers().create(
 *     "alice@example.com", "Alice", "Smith", null
 * );
 *
 * Order order = commerce.orders().create(
 *     customer.getId(),
 *     "[{\"sku\":\"SKU-001\",\"name\":\"Widget\",\"quantity\":2,\"unit_price\":29.99}]",
 *     "USD"
 * );
 *
 * commerce.close();
 * }</pre>
 */
public class Commerce implements AutoCloseable {

    static {
        NativeLoader.load();
    }

    private long nativePtr;
    private final Customers customers;
    private final Orders orders;
    private final Products products;
    private final Inventory inventory;
    private final Returns returns;
    private final Payments payments;
    private final Carts carts;
    private final Analytics analytics;

    /**
     * Create a new Commerce instance.
     *
     * @param dbPath Path to SQLite database file, or ":memory:" for in-memory database
     * @throws StateSetException if database initialization fails
     */
    public Commerce(String dbPath) {
        this.nativePtr = nativeCreate(dbPath);
        if (this.nativePtr == 0) {
            throw new StateSetException("Failed to create commerce instance");
        }

        this.customers = new Customers(this.nativePtr);
        this.orders = new Orders(this.nativePtr);
        this.products = new Products(this.nativePtr);
        this.inventory = new Inventory(this.nativePtr);
        this.returns = new Returns(this.nativePtr);
        this.payments = new Payments(this.nativePtr);
        this.carts = new Carts(this.nativePtr);
        this.analytics = new Analytics(this.nativePtr);
    }

    /**
     * Get the Customers API.
     * @return Customers API instance
     */
    public Customers customers() {
        return customers;
    }

    /**
     * Get the Orders API.
     * @return Orders API instance
     */
    public Orders orders() {
        return orders;
    }

    /**
     * Get the Products API.
     * @return Products API instance
     */
    public Products products() {
        return products;
    }

    /**
     * Get the Inventory API.
     * @return Inventory API instance
     */
    public Inventory inventory() {
        return inventory;
    }

    /**
     * Get the Returns API.
     * @return Returns API instance
     */
    public Returns returns() {
        return returns;
    }

    /**
     * Get the Payments API.
     * @return Payments API instance
     */
    public Payments payments() {
        return payments;
    }

    /**
     * Get the Carts API.
     * @return Carts API instance
     */
    public Carts carts() {
        return carts;
    }

    /**
     * Get the Analytics API.
     * @return Analytics API instance
     */
    public Analytics analytics() {
        return analytics;
    }

    /**
     * Execute a versioned commerce kernel command under operator-supplied policy.
     *
     * @param commandJson CommandEnvelope JSON
     * @param policyJson KernelPolicy JSON
     * @return Durable ExecutionReceipt JSON
     */
    public String executeKernelCommand(String commandJson, String policyJson) {
        if (nativePtr == 0) {
            throw new StateSetException("Commerce instance is closed");
        }
        return nativeExecuteKernelCommand(nativePtr, commandJson, policyJson);
    }

    /**
     * Authorize and claim a typed external host effect under operator-supplied policy.
     */
    public String beginKernelHostEffect(String commandJson, String policyJson) {
        if (nativePtr == 0) {
            throw new StateSetException("Commerce instance is closed");
        }
        return nativeBeginKernelHostEffect(nativePtr, commandJson, policyJson);
    }

    /**
     * Seal verified evidence obtained by the worker holding the original dispatch token.
     */
    public String finishKernelHostEffect(
            String commandJson, String policyJson, String confirmationJson) {
        if (nativePtr == 0) {
            throw new StateSetException("Commerce instance is closed");
        }
        return nativeFinishKernelHostEffect(nativePtr, commandJson, policyJson, confirmationJson);
    }

    /**
     * Record independently verified operator evidence after an ambiguous host outcome.
     */
    public String reconcileKernelHostEffect(String commandJson, String policyJson) {
        if (nativePtr == 0) {
            throw new StateSetException("Commerce instance is closed");
        }
        return nativeReconcileKernelHostEffect(nativePtr, commandJson, policyJson);
    }

    /**
     * Export an offline-verifiable CNSA 2.0 (SHA-384) store state proof as JSON.
     */
    public String exportStateProof(String storeId) {
        if (nativePtr == 0) {
            throw new StateSetException("Commerce instance is closed");
        }
        return nativeExportStateProof(nativePtr, storeId);
    }

    /**
     * Export an Ed25519-signed state proof envelope ({@code { public_key_hex, signed_state_proof }}) as JSON.
     */
    public String exportSignedStateProof(
            String signerId, String signingKeySeedHex, String storeId) {
        if (nativePtr == 0) {
            throw new StateSetException("Commerce instance is closed");
        }
        return nativeExportSignedStateProof(nativePtr, signerId, signingKeySeedHex, storeId);
    }

    /**
     * Export a CNSA 2.0 Level 5 FIPS 204 ML-DSA-87 signed state proof envelope as JSON.
     */
    public String exportSignedStateProofMlDsa87(
            String signerId, String mldsa87SeedHex, String storeId) {
        if (nativePtr == 0) {
            throw new StateSetException("Commerce instance is closed");
        }
        return nativeExportSignedStateProofMlDsa87(nativePtr, signerId, mldsa87SeedHex, storeId);
    }

    /**
     * Export a pure CNSA 2.0 Level 5 FIPS 204 ML-DSA-87 signed state proof over the full 48-byte SHA-384 digest.
     */
    public String exportSignedStateProofMlDsa87Sha384(
            String signerId, String mldsa87SeedHex, String storeId) {
        if (nativePtr == 0) {
            throw new StateSetException("Commerce instance is closed");
        }
        return nativeExportSignedStateProofMlDsa87Sha384(nativePtr, signerId, mldsa87SeedHex, storeId);
    }

    /**
     * Export a hybrid Ed25519 + ML-DSA-87 signed state proof over the full 48-byte SHA-384 digest.
     */
    public String exportSignedStateProofHybridSha384(
            String signerId, String ed25519SeedHex, String mldsa87SeedHex, String storeId) {
        if (nativePtr == 0) {
            throw new StateSetException("Commerce instance is closed");
        }
        return nativeExportSignedStateProofHybridSha384(
                nativePtr, signerId, ed25519SeedHex, mldsa87SeedHex, storeId);
    }

    /**
     * Verify a CNSA 2.0 (SHA-384) store state proof completely offline.
     */
    public static String verifyStateProof(String proofJson) {
        return nativeVerifyStateProof(proofJson);
    }

    /**
     * Verify an Ed25519-signed store state proof completely offline using a 64-char hex public key.
     */
    public static String verifySignedStateProof(String signedJson, String publicKeyHex) {
        return nativeVerifySignedStateProof(signedJson, publicKeyHex);
    }

    /**
     * Verify a pure CNSA 2.0 Level 5 FIPS 204 ML-DSA-87 signed state proof completely offline.
     */
    public static String verifySignedStateProofMlDsa87(
            String signedJson, String mldsa87PublicKeyHex) {
        return nativeVerifySignedStateProofMlDsa87(signedJson, mldsa87PublicKeyHex);
    }

    /**
     * Verify an M-of-N Ed25519 quorum state proof completely offline.
     */
    public static String verifyQuorumStateProof(
            String quorumJson, String trustedKeysJson, int requiredThreshold) {
        return nativeVerifyQuorumStateProof(quorumJson, trustedKeysJson, requiredThreshold);
    }

    /**
     * Verify a pure ML-DSA-87 signed state proof offline under an explicit security policy
     * ({@code legacy_compatible}, {@code post_quantum_required}, or {@code cnsa2_strict}).
     */
    public static String verifySignedStateProofMlDsa87WithPolicy(
            String signedJson, String mldsa87PublicKeyHex, String policy) {
        return nativeVerifySignedStateProofMlDsa87WithPolicy(signedJson, mldsa87PublicKeyHex, policy);
    }

    /**
     * Verify a hybrid Ed25519+ML-DSA-87 signed state proof offline under an explicit security policy.
     */
    public static String verifySignedStateProofHybridWithPolicy(
            String signedJson,
            String ed25519PublicKeyHex,
            String mldsa87PublicKeyHex,
            String policy) {
        return nativeVerifySignedStateProofHybridWithPolicy(
                signedJson, ed25519PublicKeyHex, mldsa87PublicKeyHex, policy);
    }

    /**
     * Verify an algorithm-agile M-of-N quorum state proof offline under an explicit security policy.
     */
    public static String verifyQuorumStateProofWithPolicy(
            String quorumJson, String trustedPqcKeysJson, int requiredThreshold, String policy) {
        return nativeVerifyQuorumStateProofWithPolicy(
                quorumJson, trustedPqcKeysJson, requiredThreshold, policy);
    }

    /**
     * Verify a dual-family PQ hard-finality checkpoint (VES_PQ_FINALITY_SHA384_V1:
     * ML-DSA-87 lattice + LMS-SHA256 / SLH-DSA-SHA2-128s hash-based quorum) offline.
     */
    public static String verifyPqFinalityCheckpoint(String checkpointJson, String policyJson) {
        return nativeVerifyPqFinalityCheckpoint(checkpointJson, policyJson);
    }

    /**
     * Verify and durably anchor a dual-family PQ hard-finality checkpoint into the store DB.
     */
    public String anchorPqFinalityCheckpoint(
            String checkpointJson,
            String policyJson,
            String expectedCheckpointSha384,
            boolean strictCnsa2) {
        checkOpen();
        return nativeAnchorPqFinalityCheckpoint(
                nativePtr, checkpointJson, policyJson, expectedCheckpointSha384, strictCnsa2);
    }

    /**
     * List durably anchored dual-family PQ hard-finality checkpoints ordered by ascending epoch.
     */
    public String listPqFinalityCheckpoints(int limit) {
        checkOpen();
        return nativeListPqFinalityCheckpoints(nativePtr, limit);
    }

    /**
     * Generate a CNSA 2.0 Level 5 FIPS 203 ML-KEM-1024 recipient keypair as JSON.
     */
    public static String generateMlKem1024Keypair(int kid) {
        return nativeGenerateMlKem1024Keypair(kid);
    }

    /**
     * Encrypt a JSON payload using CNSA 2.0 Level 5 ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM.
     */
    public static String encryptPayloadCnsa2(
            String payloadJson, String aadParamsJson, String recipientsJson) {
        return nativeEncryptPayloadCnsa2(payloadJson, aadParamsJson, recipientsJson);
    }

    /**
     * Decrypt a CNSA 2.0 ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM payload JSON.
     */
    public static String decryptPayloadCnsa2(
            String payloadEncryptedJson,
            String aadHex,
            int recipientKid,
            String pqSeedHex,
            String expectedPlainHashHex) {
        return nativeDecryptPayloadCnsa2(
                payloadEncryptedJson, aadHex, recipientKid, pqSeedHex, expectedPlainHashHex);
    }

    /**
     * Close the commerce instance and release native resources.
     */
    @Override
    public void close() {
        if (nativePtr != 0) {
            nativeDestroy(nativePtr);
            nativePtr = 0;
        }
    }

    // Native methods
    private static native long nativeCreate(String dbPath);
    private static native void nativeDestroy(long ptr);
    private static native String nativeExecuteKernelCommand(long ptr, String commandJson, String policyJson);
    private static native String nativeBeginKernelHostEffect(long ptr, String commandJson, String policyJson);
    private static native String nativeFinishKernelHostEffect(
            long ptr, String commandJson, String policyJson, String confirmationJson);
    private static native String nativeReconcileKernelHostEffect(long ptr, String commandJson, String policyJson);
    private static native String nativeExportStateProof(long ptr, String storeId);
    private static native String nativeExportSignedStateProof(
            long ptr, String signerId, String signingKeySeedHex, String storeId);
    private static native String nativeExportSignedStateProofMlDsa87(
            long ptr, String signerId, String mldsa87SeedHex, String storeId);
    private static native String nativeExportSignedStateProofMlDsa87Sha384(
            long ptr, String signerId, String mldsa87SeedHex, String storeId);
    private static native String nativeExportSignedStateProofHybridSha384(
            long ptr, String signerId, String ed25519SeedHex, String mldsa87SeedHex, String storeId);
    private static native String nativeVerifyStateProof(String proofJson);
    private static native String nativeVerifySignedStateProof(String signedJson, String publicKeyHex);
    private static native String nativeVerifySignedStateProofMlDsa87(
            String signedJson, String mldsa87PublicKeyHex);
    private static native String nativeVerifySignedStateProofMlDsa87WithPolicy(
            String signedJson, String mldsa87PublicKeyHex, String policy);
    private static native String nativeVerifySignedStateProofHybridWithPolicy(
            String signedJson,
            String ed25519PublicKeyHex,
            String mldsa87PublicKeyHex,
            String policy);
    private static native String nativeVerifyQuorumStateProof(
            String quorumJson, String trustedKeysJson, int requiredThreshold);
    private static native String nativeVerifyQuorumStateProofWithPolicy(
            String quorumJson, String trustedPqcKeysJson, int requiredThreshold, String policy);
    private static native String nativeVerifyPqFinalityCheckpoint(
            String checkpointJson, String policyJson);
    private static native String nativeAnchorPqFinalityCheckpoint(
            long ptr,
            String checkpointJson,
            String policyJson,
            String expectedCheckpointSha384,
            boolean strictCnsa2);
    private static native String nativeListPqFinalityCheckpoints(long ptr, int limit);
    private static native String nativeGenerateMlKem1024Keypair(int kid);
    private static native String nativeEncryptPayloadCnsa2(
            String payloadJson, String aadParamsJson, String recipientsJson);
    private static native String nativeDecryptPayloadCnsa2(
            String payloadEncryptedJson,
            String aadHex,
            int recipientKid,
            String pqSeedHex,
            String expectedPlainHashHex);
}
