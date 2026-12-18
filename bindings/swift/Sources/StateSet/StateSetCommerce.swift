import Foundation
import StateSetC

/// StateSet Embedded Commerce - The SQLite of Commerce
///
/// A zero-dependency, local-first commerce engine for Swift/iOS applications.
///
/// Example usage:
/// ```swift
/// let commerce = try StateSetCommerce(dbPath: "store.db")
///
/// let customer = try commerce.customers.create(
///     email: "alice@example.com",
///     firstName: "Alice",
///     lastName: "Smith"
/// )
///
/// let product = try commerce.products.create(
///     name: "Premium Widget",
///     sku: "WIDGET-001",
///     price: 29.99
/// )
///
/// let order = try commerce.orders.create(
///     customerId: customer.id,
///     items: [OrderItem(sku: "WIDGET-001", name: "Widget", quantity: 2, unitPrice: 29.99)],
///     currency: "USD"
/// )
/// ```
public final class StateSetCommerce {
    private var handle: StateSetHandle?
    internal let store = StateSetSwiftStore()

    /// Customers API
    public private(set) lazy var customers = CustomersAPI(commerce: self)

    /// Products API
    public private(set) lazy var products = ProductsAPI(commerce: self)

    /// Orders API
    public private(set) lazy var orders = OrdersAPI(commerce: self)

    /// Inventory API
    public private(set) lazy var inventory = InventoryAPI(commerce: self)

    /// Carts API
    public private(set) lazy var carts = CartsAPI(commerce: self)

    /// Returns API
    public private(set) lazy var returns = ReturnsAPI(commerce: self)

    /// Payments API
    public private(set) lazy var payments = PaymentsAPI(commerce: self)

    /// Analytics API
    public private(set) lazy var analytics = AnalyticsAPI(commerce: self)

    /// Shipments API
    public private(set) lazy var shipments = ShipmentsAPI(commerce: self)

    /// Warranties API
    public private(set) lazy var warranties = WarrantiesAPI(commerce: self)

    /// Suppliers API
    public private(set) lazy var suppliers = SuppliersAPI(commerce: self)

    /// Purchase Orders API
    public private(set) lazy var purchaseOrders = PurchaseOrdersAPI(commerce: self)

    /// Invoices API
    public private(set) lazy var invoices = InvoicesAPI(commerce: self)

    /// Bill of Materials API
    public private(set) lazy var bom = BOMAPI(commerce: self)

    /// Work Orders API
    public private(set) lazy var workOrders = WorkOrdersAPI(commerce: self)

    /// Currency API
    public private(set) lazy var currency = CurrencyAPI(commerce: self)

    /// Subscriptions API
    public private(set) lazy var subscriptions = SubscriptionsAPI(commerce: self)

    /// Promotions API
    public private(set) lazy var promotions = PromotionsAPI(commerce: self)

    /// Tax API
    public private(set) lazy var tax = TaxAPI(commerce: self)

    /// Quality API
    public private(set) lazy var quality = QualityAPI(commerce: self)

    /// Lots API
    public private(set) lazy var lots = LotsAPI(commerce: self)

    /// Serials API
    public private(set) lazy var serials = SerialsAPI(commerce: self)

    /// Warehouse API
    public private(set) lazy var warehouse = WarehouseAPI(commerce: self)

    /// Receiving API
    public private(set) lazy var receiving = ReceivingAPI(commerce: self)

    /// Fulfillment API
    public private(set) lazy var fulfillment = FulfillmentAPI(commerce: self)

    /// Accounts Payable API
    public private(set) lazy var accountsPayable = AccountsPayableAPI(commerce: self)

    /// Accounts Receivable API
    public private(set) lazy var accountsReceivable = AccountsReceivableAPI(commerce: self)

    /// Cost Accounting API
    public private(set) lazy var costAccounting = CostAccountingAPI(commerce: self)

    /// Credit API
    public private(set) lazy var credit = CreditAPI(commerce: self)

    /// Backorders API
    public private(set) lazy var backorders = BackordersAPI(commerce: self)

    /// General Ledger API
    public private(set) lazy var generalLedger = GeneralLedgerAPI(commerce: self)

    /// Create a new Commerce instance
    /// - Parameter dbPath: Path to SQLite database file, or ":memory:" for in-memory database
    /// - Throws: StateSetError if database initialization fails
    public init(dbPath: String) throws {
        handle = stateset_commerce_new(dbPath)
        if handle == nil {
            throw StateSetError.initializationFailed("Failed to create commerce instance")
        }
    }

    deinit {
        close()
    }

    /// Close the commerce instance and release native resources
    public func close() {
        if let h = handle {
            stateset_commerce_free(h)
            handle = nil
        }
    }

    internal func getHandle() throws -> StateSetHandle {
        guard let h = handle else {
            throw StateSetError.invalidHandle
        }
        return h
    }

    internal func parseJSON<T: Decodable>(_ ptr: UnsafeMutablePointer<CChar>?) throws -> T {
        guard let ptr = ptr else {
            throw StateSetError.nullPointer
        }
        defer { stateset_string_free(ptr) }

        let jsonString = String(cString: ptr)
        guard let data = jsonString.data(using: .utf8) else {
            throw StateSetError.invalidJSON("Failed to convert string to data")
        }

        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try decoder.decode(T.self, from: data)
    }

    internal func parseOptionalJSON<T: Decodable>(_ ptr: UnsafeMutablePointer<CChar>?) -> T? {
        guard let ptr = ptr else { return nil }
        defer { stateset_string_free(ptr) }

        let jsonString = String(cString: ptr)
        guard let data = jsonString.data(using: .utf8) else { return nil }

        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try? decoder.decode(T.self, from: data)
    }

    private func readRawJSON(_ ptr: UnsafeMutablePointer<CChar>?) throws -> String {
        guard let ptr = ptr else {
            throw StateSetError.nullPointer
        }
        defer { stateset_string_free(ptr) }
        return String(cString: ptr)
    }

    /// Execute a versioned commerce kernel command under operator-supplied policy and return receipt JSON.
    public func executeKernelCommand(commandJSON: String, policyJSON: String) throws -> String {
        let h = try getHandle()
        return try readRawJSON(stateset_execute_kernel_command(h, commandJSON, policyJSON))
    }

    /// Authorize and claim a typed external host effect under operator-supplied policy.
    public func beginKernelHostEffect(commandJSON: String, policyJSON: String) throws -> String {
        let h = try getHandle()
        return try readRawJSON(stateset_begin_kernel_host_effect(h, commandJSON, policyJSON))
    }

    /// Seal verified evidence obtained by the worker holding the original dispatch token.
    public func finishKernelHostEffect(
        commandJSON: String,
        policyJSON: String,
        confirmationJSON: String
    ) throws -> String {
        let h = try getHandle()
        return try readRawJSON(
            stateset_finish_kernel_host_effect(h, commandJSON, policyJSON, confirmationJSON)
        )
    }

    /// Record independently verified operator evidence after an ambiguous host outcome.
    public func reconcileKernelHostEffect(commandJSON: String, policyJSON: String) throws -> String {
        let h = try getHandle()
        return try readRawJSON(stateset_reconcile_kernel_host_effect(h, commandJSON, policyJSON))
    }

    /// Export an offline-verifiable CNSA 2.0 (SHA-384) store state proof as JSON.
    public func exportStateProof(storeID: String? = nil) throws -> String {
        let h = try getHandle()
        return try readRawJSON(stateset_kernel_audit_export_state_proof(h, storeID))
    }

    /// Export an Ed25519-signed state proof envelope (`{ public_key_hex, signed_state_proof }`) as JSON.
    public func exportSignedStateProof(
        signerID: String,
        signingKeySeedHex: String,
        storeID: String? = nil
    ) throws -> String {
        let h = try getHandle()
        return try readRawJSON(
            stateset_kernel_audit_export_signed_state_proof(h, signerID, signingKeySeedHex, storeID)
        )
    }

    /// Export a CNSA 2.0 Level 5 FIPS 204 ML-DSA-87 signed state proof envelope as JSON.
    public func exportSignedStateProofMlDsa87(
        signerID: String,
        mldsa87SeedHex: String,
        storeID: String? = nil
    ) throws -> String {
        let h = try getHandle()
        return try readRawJSON(
            stateset_kernel_audit_export_signed_state_proof_mldsa87(h, signerID, mldsa87SeedHex, storeID)
        )
    }

    /// Export a pure CNSA 2.0 Level 5 FIPS 204 ML-DSA-87 signed state proof over the full 48-byte SHA-384 digest.
    public func exportSignedStateProofMlDsa87Sha384(
        signerID: String,
        mldsa87SeedHex: String,
        storeID: String? = nil
    ) throws -> String {
        let h = try getHandle()
        return try readRawJSON(
            stateset_kernel_audit_export_signed_state_proof_mldsa87_sha384(h, signerID, mldsa87SeedHex, storeID)
        )
    }

    /// Export a hybrid Ed25519 + ML-DSA-87 signed state proof over the full 48-byte SHA-384 digest.
    public func exportSignedStateProofHybridSha384(
        signerID: String,
        ed25519SeedHex: String,
        mldsa87SeedHex: String,
        storeID: String? = nil
    ) throws -> String {
        let h = try getHandle()
        return try readRawJSON(
            stateset_kernel_audit_export_signed_state_proof_hybrid_sha384(
                h,
                signerID,
                ed25519SeedHex,
                mldsa87SeedHex,
                storeID
            )
        )
    }

    /// Verify a CNSA 2.0 (SHA-384) store state proof completely offline.
    public static func verifyStateProof(_ proofJSON: String) throws -> String {
        guard let ptr = stateset_kernel_audit_verify_state_proof(proofJSON) else {
            throw StateSetError.nullPointer
        }
        defer { stateset_string_free(ptr) }
        return String(cString: ptr)
    }

    /// Verify an Ed25519-signed store state proof completely offline using a 64-char hex public key.
    public static func verifySignedStateProof(_ signedJSON: String, publicKeyHex: String) throws -> String {
        guard let ptr = stateset_kernel_audit_verify_signed_state_proof(signedJSON, publicKeyHex) else {
            throw StateSetError.nullPointer
        }
        defer { stateset_string_free(ptr) }
        return String(cString: ptr)
    }

    /// Verify a pure CNSA 2.0 Level 5 FIPS 204 ML-DSA-87 signed state proof completely offline.
    public static func verifySignedStateProofMlDsa87(
        _ signedJSON: String,
        mldsa87PublicKeyHex: String
    ) throws -> String {
        guard let ptr = stateset_kernel_audit_verify_signed_state_proof_mldsa87(
            signedJSON,
            mldsa87PublicKeyHex
        ) else {
            throw StateSetError.nullPointer
        }
        defer { stateset_string_free(ptr) }
        return String(cString: ptr)
    }

    /// Verify an M-of-N Ed25519 quorum state proof completely offline.
    public static func verifyQuorumStateProof(
        _ quorumJSON: String,
        trustedKeysJSON: String,
        requiredThreshold: Int
    ) throws -> String {
        guard requiredThreshold >= 0 else {
            throw StateSetError.operationFailed("requiredThreshold must be non-negative")
        }
        guard let ptr = stateset_kernel_audit_verify_quorum_state_proof(
            quorumJSON,
            trustedKeysJSON,
            requiredThreshold
        ) else {
            throw StateSetError.nullPointer
        }
        defer { stateset_string_free(ptr) }
        return String(cString: ptr)
    }

    /// Verify a pure ML-DSA-87 signed state proof offline under an explicit security policy
    /// (`legacy_compatible`, `post_quantum_required`, or `cnsa2_strict`).
    public static func verifySignedStateProofMlDsa87WithPolicy(
        _ signedJSON: String,
        mldsa87PublicKeyHex: String,
        policy: String
    ) throws -> String {
        guard let ptr = stateset_kernel_audit_verify_signed_state_proof_mldsa87_with_policy(
            signedJSON,
            mldsa87PublicKeyHex,
            policy
        ) else {
            throw StateSetError.nullPointer
        }
        defer { stateset_string_free(ptr) }
        return String(cString: ptr)
    }

    /// Verify a hybrid Ed25519+ML-DSA-87 signed state proof offline under an explicit security policy.
    public static func verifySignedStateProofHybridWithPolicy(
        _ signedJSON: String,
        ed25519PublicKeyHex: String,
        mldsa87PublicKeyHex: String,
        policy: String
    ) throws -> String {
        guard let ptr = stateset_kernel_audit_verify_signed_state_proof_hybrid_with_policy(
            signedJSON,
            ed25519PublicKeyHex,
            mldsa87PublicKeyHex,
            policy
        ) else {
            throw StateSetError.nullPointer
        }
        defer { stateset_string_free(ptr) }
        return String(cString: ptr)
    }

    /// Verify an algorithm-agile M-of-N quorum state proof offline under an explicit security policy.
    public static func verifyQuorumStateProofWithPolicy(
        _ quorumJSON: String,
        trustedPqcKeysJSON: String,
        requiredThreshold: Int,
        policy: String
    ) throws -> String {
        guard requiredThreshold >= 0 else {
            throw StateSetError.operationFailed("requiredThreshold must be non-negative")
        }
        guard let ptr = stateset_kernel_audit_verify_quorum_state_proof_with_policy(
            quorumJSON,
            trustedPqcKeysJSON,
            requiredThreshold,
            policy
        ) else {
            throw StateSetError.nullPointer
        }
        defer { stateset_string_free(ptr) }
        return String(cString: ptr)
    }

    /// Verify a dual-family PQ hard-finality checkpoint (VES_PQ_FINALITY_SHA384_V1) offline.
    public static func verifyPqFinalityCheckpoint(
        _ checkpointJSON: String,
        policyJSON: String
    ) throws -> String {
        guard let ptr = stateset_kernel_audit_verify_pq_finality_checkpoint(
            checkpointJSON,
            policyJSON
        ) else {
            throw StateSetError.nullPointer
        }
        defer { stateset_string_free(ptr) }
        return String(cString: ptr)
    }

    /// Verify and durably anchor a dual-family PQ hard-finality checkpoint into the store DB.
    public func anchorPqFinalityCheckpoint(
        _ checkpointJSON: String,
        policyJSON: String,
        expectedCheckpointSha384: String? = nil,
        strictCnsa2: Bool = false
    ) throws -> String {
        guard let handle = handle else {
            throw StateSetError.invalidHandle
        }
        let ptr: UnsafeMutablePointer<CChar>?
        if let expected = expectedCheckpointSha384 {
            ptr = stateset_kernel_audit_anchor_pq_finality_checkpoint(
                handle,
                checkpointJSON,
                policyJSON,
                expected,
                strictCnsa2 ? 1 : 0
            )
        } else {
            ptr = stateset_kernel_audit_anchor_pq_finality_checkpoint(
                handle,
                checkpointJSON,
                policyJSON,
                nil,
                strictCnsa2 ? 1 : 0
            )
        }
        guard let resultPtr = ptr else {
            throw StateSetError.nullPointer
        }
        defer { stateset_string_free(resultPtr) }
        return String(cString: resultPtr)
    }

    /// List durably anchored dual-family PQ hard-finality checkpoints ordered by ascending epoch.
    public func listPqFinalityCheckpoints(limit: Int32 = 200) throws -> String {
        guard let handle = handle else {
            throw StateSetError.invalidHandle
        }
        guard let ptr = stateset_kernel_audit_list_pq_finality_checkpoints(handle, limit) else {
            throw StateSetError.nullPointer
        }
        defer { stateset_string_free(ptr) }
        return String(cString: ptr)
    }

    /// Generate a CNSA 2.0 Level 5 FIPS 203 ML-KEM-1024 recipient keypair as JSON.
    public static func generateMlKem1024Keypair(kid: UInt32) throws -> String {
        guard let ptr = stateset_kernel_audit_generate_mlkem1024_keypair(kid) else {
            throw StateSetError.nullPointer
        }
        defer { stateset_string_free(ptr) }
        return String(cString: ptr)
    }

    /// Encrypt a JSON payload using CNSA 2.0 Level 5 ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM.
    public static func encryptPayloadCnsa2(
        _ payloadJSON: String,
        aadParamsJSON: String,
        recipientsJSON: String
    ) throws -> String {
        guard let ptr = stateset_kernel_audit_encrypt_payload_cnsa2(
            payloadJSON,
            aadParamsJSON,
            recipientsJSON
        ) else {
            throw StateSetError.nullPointer
        }
        defer { stateset_string_free(ptr) }
        return String(cString: ptr)
    }

    /// Decrypt a CNSA 2.0 ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM payload JSON.
    public static func decryptPayloadCnsa2(
        _ payloadEncryptedJSON: String,
        aadHex: String,
        recipientKid: UInt32,
        pqSeedHex: String,
        expectedPlainHashHex: String
    ) throws -> String {
        guard let ptr = stateset_kernel_audit_decrypt_payload_cnsa2(
            payloadEncryptedJSON,
            aadHex,
            recipientKid,
            pqSeedHex,
            expectedPlainHashHex
        ) else {
            throw StateSetError.nullPointer
        }
        defer { stateset_string_free(ptr) }
        return String(cString: ptr)
    }
}

/// StateSet error types
public enum StateSetError: Error, LocalizedError {
    case initializationFailed(String)
    case invalidHandle
    case nullPointer
    case invalidJSON(String)
    case invalidUUID
    case operationFailed(String)

    public var errorDescription: String? {
        switch self {
        case .initializationFailed(let msg): return "Initialization failed: \(msg)"
        case .invalidHandle: return "Invalid commerce handle"
        case .nullPointer: return "Null pointer returned from native code"
        case .invalidJSON(let msg): return "Invalid JSON: \(msg)"
        case .invalidUUID: return "Invalid UUID format"
        case .operationFailed(let msg): return "Operation failed: \(msg)"
        }
    }
}
