using System.Runtime.InteropServices;
using System.Text.Json;

namespace StateSet.Embedded;

/// <summary>
/// StateSet Embedded Commerce - The SQLite of Commerce
///
/// A zero-dependency, local-first commerce engine for .NET applications.
/// </summary>
/// <example>
/// <code>
/// using var commerce = new StateSetCommerce("store.db");
///
/// var customer = commerce.Customers.Create(
///     email: "alice@example.com",
///     firstName: "Alice",
///     lastName: "Smith"
/// );
///
/// var product = commerce.Products.Create(
///     name: "Premium Widget",
///     sku: "WIDGET-001",
///     price: 29.99m
/// );
///
/// var order = commerce.Orders.Create(
///     customerId: customer.Id,
///     items: new[] { new OrderItem { Sku = "WIDGET-001", Name = "Widget", Quantity = 2, UnitPrice = 29.99 } },
///     currency: "USD"
/// );
/// </code>
/// </example>
public sealed class StateSetCommerce : IDisposable
{
    private IntPtr _handle;
    private bool _disposed;
    internal StateSetDotNetStore Store { get; } = new();

    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        PropertyNameCaseInsensitive = true,
        PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower
    };

    /// <summary>
    /// Customers API
    /// </summary>
    public CustomersApi Customers { get; }

    /// <summary>
    /// Products API
    /// </summary>
    public ProductsApi Products { get; }

    /// <summary>
    /// Orders API
    /// </summary>
    public OrdersApi Orders { get; }

    /// <summary>
    /// Inventory API
    /// </summary>
    public InventoryApi Inventory { get; }

    /// <summary>
    /// Carts API
    /// </summary>
    public CartsApi Carts { get; }

    /// <summary>
    /// Returns API
    /// </summary>
    public ReturnsApi Returns { get; }

    /// <summary>
    /// Payments API
    /// </summary>
    public PaymentsApi Payments { get; }

    /// <summary>
    /// Analytics API
    /// </summary>
    public AnalyticsApi Analytics { get; }

    /// <summary>
    /// Shipments API
    /// </summary>
    public ShipmentsApi Shipments { get; }

    /// <summary>
    /// Warranties API
    /// </summary>
    public WarrantiesApi Warranties { get; }

    /// <summary>
    /// Suppliers API
    /// </summary>
    public SuppliersApi Suppliers { get; }

    /// <summary>
    /// Purchase Orders API
    /// </summary>
    public PurchaseOrdersApi PurchaseOrders { get; }

    /// <summary>
    /// Invoices API
    /// </summary>
    public InvoicesApi Invoices { get; }

    /// <summary>
    /// Bill of Materials API
    /// </summary>
    public BomApi Bom { get; }

    /// <summary>
    /// Work Orders API
    /// </summary>
    public WorkOrdersApi WorkOrders { get; }

    /// <summary>
    /// Currency API
    /// </summary>
    public CurrencyApi Currency { get; }

    /// <summary>
    /// Subscriptions API
    /// </summary>
    public SubscriptionsApi Subscriptions { get; }

    /// <summary>
    /// Promotions API
    /// </summary>
    public PromotionsApi Promotions { get; }

    /// <summary>
    /// Tax API
    /// </summary>
    public TaxApi Tax { get; }

    /// <summary>
    /// Quality API
    /// </summary>
    public QualityApi Quality { get; }

    /// <summary>
    /// Lots API
    /// </summary>
    public LotsApi Lots { get; }

    /// <summary>
    /// Serials API
    /// </summary>
    public SerialsApi Serials { get; }

    /// <summary>
    /// Warehouse API
    /// </summary>
    public WarehouseApi Warehouse { get; }

    /// <summary>
    /// Receiving API
    /// </summary>
    public ReceivingApi Receiving { get; }

    /// <summary>
    /// Fulfillment API
    /// </summary>
    public FulfillmentApi Fulfillment { get; }

    /// <summary>
    /// Accounts Payable API
    /// </summary>
    public AccountsPayableApi AccountsPayable { get; }

    /// <summary>
    /// Accounts Receivable API
    /// </summary>
    public AccountsReceivableApi AccountsReceivable { get; }

    /// <summary>
    /// Cost Accounting API
    /// </summary>
    public CostAccountingApi CostAccounting { get; }

    /// <summary>
    /// Credit API
    /// </summary>
    public CreditApi Credit { get; }

    /// <summary>
    /// Backorders API
    /// </summary>
    public BackordersApi Backorders { get; }

    /// <summary>
    /// General Ledger API
    /// </summary>
    public GeneralLedgerApi GeneralLedger { get; }

    /// <summary>
    /// Create a new Commerce instance
    /// </summary>
    /// <param name="dbPath">Path to SQLite database file, or ":memory:" for in-memory database</param>
    /// <exception cref="StateSetException">Thrown if database initialization fails</exception>
    public StateSetCommerce(string dbPath)
    {
        _handle = NativeMethods.stateset_commerce_new(dbPath);
        if (_handle == IntPtr.Zero)
        {
            throw new StateSetException("Failed to create commerce instance");
        }

        Customers = new CustomersApi(this);
        Products = new ProductsApi(this);
        Orders = new OrdersApi(this);
        Inventory = new InventoryApi(this);
        Carts = new CartsApi(this);
        Returns = new ReturnsApi(this);
        Payments = new PaymentsApi(this);
        Analytics = new AnalyticsApi(this);
        Shipments = new ShipmentsApi(this);
        Warranties = new WarrantiesApi(this);
        Suppliers = new SuppliersApi(this);
        PurchaseOrders = new PurchaseOrdersApi(this);
        Invoices = new InvoicesApi(this);
        Bom = new BomApi(this);
        WorkOrders = new WorkOrdersApi(this);
        Currency = new CurrencyApi(this);
        Subscriptions = new SubscriptionsApi(this);
        Promotions = new PromotionsApi(this);
        Tax = new TaxApi(this);
        Quality = new QualityApi(this);
        Lots = new LotsApi(this);
        Serials = new SerialsApi(this);
        Warehouse = new WarehouseApi(this);
        Receiving = new ReceivingApi(this);
        Fulfillment = new FulfillmentApi(this);
        AccountsPayable = new AccountsPayableApi(this);
        AccountsReceivable = new AccountsReceivableApi(this);
        CostAccounting = new CostAccountingApi(this);
        Credit = new CreditApi(this);
        Backorders = new BackordersApi(this);
        GeneralLedger = new GeneralLedgerApi(this);
    }

    internal IntPtr Handle
    {
        get
        {
            ObjectDisposedException.ThrowIf(_disposed, this);
            return _handle;
        }
    }

    internal static T? ParseJson<T>(IntPtr ptr) where T : class
    {
        if (ptr == IntPtr.Zero)
            return null;

        try
        {
            var json = Marshal.PtrToStringUTF8(ptr);
            if (string.IsNullOrEmpty(json))
                return null;

            return JsonSerializer.Deserialize<T>(json, JsonOptions);
        }
        finally
        {
            NativeMethods.stateset_string_free(ptr);
        }
    }

    internal static T ParseJsonRequired<T>(IntPtr ptr) where T : class
    {
        var result = ParseJson<T>(ptr);
        return result ?? throw new StateSetException("Failed to parse response");
    }

    internal static List<T> ParseJsonList<T>(IntPtr ptr) where T : class
    {
        if (ptr == IntPtr.Zero)
            return new List<T>();

        try
        {
            var json = Marshal.PtrToStringUTF8(ptr);
            if (string.IsNullOrEmpty(json))
                return new List<T>();

            return JsonSerializer.Deserialize<List<T>>(json, JsonOptions) ?? new List<T>();
        }
        finally
        {
            NativeMethods.stateset_string_free(ptr);
        }
    }

    private static string ReadRawJsonRequired(IntPtr ptr, string operation)
    {
        if (ptr == IntPtr.Zero)
            throw new StateSetException($"{operation} failed");

        try
        {
            return Marshal.PtrToStringUTF8(ptr)
                ?? throw new StateSetException($"{operation} returned empty response");
        }
        finally
        {
            NativeMethods.stateset_string_free(ptr);
        }
    }

    /// <summary>
    /// Execute a versioned commerce kernel command under operator-supplied policy and return receipt JSON.
    /// </summary>
    public string ExecuteKernelCommand(string commandJson, string policyJson)
    {
        var handle = GetHandle();
        return ReadRawJsonRequired(
            NativeMethods.stateset_execute_kernel_command(handle, commandJson, policyJson),
            nameof(ExecuteKernelCommand));
    }

    /// <summary>
    /// Authorize and claim a typed external host effect under operator-supplied policy.
    /// </summary>
    public string BeginKernelHostEffect(string commandJson, string policyJson)
    {
        var handle = GetHandle();
        return ReadRawJsonRequired(
            NativeMethods.stateset_begin_kernel_host_effect(handle, commandJson, policyJson),
            nameof(BeginKernelHostEffect));
    }

    /// <summary>
    /// Seal verified evidence obtained by the worker holding the original dispatch token.
    /// </summary>
    public string FinishKernelHostEffect(string commandJson, string policyJson, string confirmationJson)
    {
        var handle = GetHandle();
        return ReadRawJsonRequired(
            NativeMethods.stateset_finish_kernel_host_effect(handle, commandJson, policyJson, confirmationJson),
            nameof(FinishKernelHostEffect));
    }

    /// <summary>
    /// Record independently verified operator evidence after an ambiguous host outcome.
    /// </summary>
    public string ReconcileKernelHostEffect(string commandJson, string policyJson)
    {
        var handle = GetHandle();
        return ReadRawJsonRequired(
            NativeMethods.stateset_reconcile_kernel_host_effect(handle, commandJson, policyJson),
            nameof(ReconcileKernelHostEffect));
    }

    /// <summary>
    /// Export an offline-verifiable CNSA 2.0 (SHA-384) store state proof as JSON.
    /// </summary>
    public string ExportStateProof(string? storeId = null)
    {
        var handle = GetHandle();
        return ReadRawJsonRequired(
            NativeMethods.stateset_kernel_audit_export_state_proof(handle, storeId),
            nameof(ExportStateProof));
    }

    /// <summary>
    /// Export an Ed25519-signed state proof envelope (`{ public_key_hex, signed_state_proof }`) as JSON.
    /// </summary>
    public string ExportSignedStateProof(string signerId, string signingKeySeedHex, string? storeId = null)
    {
        var handle = GetHandle();
        return ReadRawJsonRequired(
            NativeMethods.stateset_kernel_audit_export_signed_state_proof(handle, signerId, signingKeySeedHex, storeId),
            nameof(ExportSignedStateProof));
    }

    /// <summary>
    /// Export a CNSA 2.0 Level 5 FIPS 204 ML-DSA-87 signed state proof envelope as JSON.
    /// </summary>
    public string ExportSignedStateProofMlDsa87(string signerId, string mldsa87SeedHex, string? storeId = null)
    {
        var handle = GetHandle();
        return ReadRawJsonRequired(
            NativeMethods.stateset_kernel_audit_export_signed_state_proof_mldsa87(handle, signerId, mldsa87SeedHex, storeId),
            nameof(ExportSignedStateProofMlDsa87));
    }

    /// <summary>
    /// Export a pure CNSA 2.0 Level 5 FIPS 204 ML-DSA-87 signed state proof over the full 48-byte SHA-384 digest.
    /// </summary>
    public string ExportSignedStateProofMlDsa87Sha384(string signerId, string mldsa87SeedHex, string? storeId = null)
    {
        var handle = GetHandle();
        return ReadRawJsonRequired(
            NativeMethods.stateset_kernel_audit_export_signed_state_proof_mldsa87_sha384(handle, signerId, mldsa87SeedHex, storeId),
            nameof(ExportSignedStateProofMlDsa87Sha384));
    }

    /// <summary>
    /// Export a hybrid Ed25519 + ML-DSA-87 signed state proof over the full 48-byte SHA-384 digest.
    /// </summary>
    public string ExportSignedStateProofHybridSha384(string signerId, string ed25519SeedHex, string mldsa87SeedHex, string? storeId = null)
    {
        var handle = GetHandle();
        return ReadRawJsonRequired(
            NativeMethods.stateset_kernel_audit_export_signed_state_proof_hybrid_sha384(handle, signerId, ed25519SeedHex, mldsa87SeedHex, storeId),
            nameof(ExportSignedStateProofHybridSha384));
    }

    /// <summary>
    /// Verify a CNSA 2.0 (SHA-384) store state proof completely offline.
    /// </summary>
    public static string VerifyStateProof(string proofJson)
    {
        return ReadRawJsonRequired(
            NativeMethods.stateset_kernel_audit_verify_state_proof(proofJson),
            nameof(VerifyStateProof));
    }

    /// <summary>
    /// Verify an Ed25519-signed store state proof completely offline using a 64-char hex public key.
    /// </summary>
    public static string VerifySignedStateProof(string signedJson, string publicKeyHex)
    {
        return ReadRawJsonRequired(
            NativeMethods.stateset_kernel_audit_verify_signed_state_proof(signedJson, publicKeyHex),
            nameof(VerifySignedStateProof));
    }

    /// <summary>
    /// Verify a pure CNSA 2.0 Level 5 FIPS 204 ML-DSA-87 signed state proof completely offline.
    /// </summary>
    public static string VerifySignedStateProofMlDsa87(string signedJson, string mldsa87PublicKeyHex)
    {
        return ReadRawJsonRequired(
            NativeMethods.stateset_kernel_audit_verify_signed_state_proof_mldsa87(signedJson, mldsa87PublicKeyHex),
            nameof(VerifySignedStateProofMlDsa87));
    }

    /// <summary>
    /// Verify an M-of-N Ed25519 quorum state proof completely offline.
    /// </summary>
    public static string VerifyQuorumStateProof(string quorumJson, string trustedKeysJson, int requiredThreshold)
    {
        if (requiredThreshold < 0)
            throw new ArgumentOutOfRangeException(nameof(requiredThreshold), "requiredThreshold must be non-negative");

        return ReadRawJsonRequired(
            NativeMethods.stateset_kernel_audit_verify_quorum_state_proof(quorumJson, trustedKeysJson, (nuint)requiredThreshold),
            nameof(VerifyQuorumStateProof));
    }

    /// <summary>
    /// Verify a pure ML-DSA-87 signed state proof offline under an explicit security policy
    /// (<c>legacy_compatible</c>, <c>post_quantum_required</c>, or <c>cnsa2_strict</c>).
    /// </summary>
    public static string VerifySignedStateProofMlDsa87WithPolicy(string signedJson, string mldsa87PublicKeyHex, string policy)
    {
        return ReadRawJsonRequired(
            NativeMethods.stateset_kernel_audit_verify_signed_state_proof_mldsa87_with_policy(signedJson, mldsa87PublicKeyHex, policy),
            nameof(VerifySignedStateProofMlDsa87WithPolicy));
    }

    /// <summary>
    /// Verify a hybrid Ed25519+ML-DSA-87 signed state proof offline under an explicit security policy.
    /// </summary>
    public static string VerifySignedStateProofHybridWithPolicy(string signedJson, string ed25519PublicKeyHex, string mldsa87PublicKeyHex, string policy)
    {
        return ReadRawJsonRequired(
            NativeMethods.stateset_kernel_audit_verify_signed_state_proof_hybrid_with_policy(signedJson, ed25519PublicKeyHex, mldsa87PublicKeyHex, policy),
            nameof(VerifySignedStateProofHybridWithPolicy));
    }

    /// <summary>
    /// Verify an algorithm-agile M-of-N quorum state proof offline under an explicit security policy.
    /// </summary>
    public static string VerifyQuorumStateProofWithPolicy(string quorumJson, string trustedPqcKeysJson, int requiredThreshold, string policy)
    {
        if (requiredThreshold < 0)
            throw new ArgumentOutOfRangeException(nameof(requiredThreshold), "requiredThreshold must be non-negative");

        return ReadRawJsonRequired(
            NativeMethods.stateset_kernel_audit_verify_quorum_state_proof_with_policy(quorumJson, trustedPqcKeysJson, (nuint)requiredThreshold, policy),
            nameof(VerifyQuorumStateProofWithPolicy));
    }

    /// <summary>
    /// Verify a dual-family PQ hard-finality checkpoint (VES_PQ_FINALITY_SHA384_V1) offline.
    /// </summary>
    public static string VerifyPqFinalityCheckpoint(string checkpointJson, string policyJson)
    {
        return ReadRawJsonRequired(
            NativeMethods.stateset_kernel_audit_verify_pq_finality_checkpoint(checkpointJson, policyJson),
            nameof(VerifyPqFinalityCheckpoint));
    }

    /// <summary>
    /// Verify and durably anchor a dual-family PQ hard-finality checkpoint into the store DB.
    /// </summary>
    public string AnchorPqFinalityCheckpoint(string checkpointJson, string policyJson, string? expectedCheckpointSha384 = null, bool strictCnsa2 = false)
    {
        var handle = GetHandle();
        return ReadRawJsonRequired(
            NativeMethods.stateset_kernel_audit_anchor_pq_finality_checkpoint(
                handle,
                checkpointJson,
                policyJson,
                expectedCheckpointSha384,
                strictCnsa2 ? 1 : 0),
            nameof(AnchorPqFinalityCheckpoint));
    }

    /// <summary>
    /// List durably anchored dual-family PQ hard-finality checkpoints ordered by ascending epoch.
    /// </summary>
    public string ListPqFinalityCheckpoints(int limit = 200)
    {
        var handle = GetHandle();
        return ReadRawJsonRequired(
            NativeMethods.stateset_kernel_audit_list_pq_finality_checkpoints(handle, limit),
            nameof(ListPqFinalityCheckpoints));
    }

    /// <summary>
    /// Generate a CNSA 2.0 Level 5 FIPS 203 ML-KEM-1024 recipient keypair as JSON.
    /// </summary>
    public static string GenerateMlKem1024Keypair(uint kid)
    {
        return ReadRawJsonRequired(
            NativeMethods.stateset_kernel_audit_generate_mlkem1024_keypair(kid),
            nameof(GenerateMlKem1024Keypair));
    }

    /// <summary>
    /// Encrypt a JSON payload using CNSA 2.0 Level 5 ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM.
    /// </summary>
    public static string EncryptPayloadCnsa2(string payloadJson, string aadParamsJson, string recipientsJson)
    {
        return ReadRawJsonRequired(
            NativeMethods.stateset_kernel_audit_encrypt_payload_cnsa2(payloadJson, aadParamsJson, recipientsJson),
            nameof(EncryptPayloadCnsa2));
    }

    /// <summary>
    /// Decrypt a CNSA 2.0 ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM payload JSON.
    /// </summary>
    public static string DecryptPayloadCnsa2(string payloadEncryptedJson, string aadHex, uint recipientKid, string pqSeedHex, string expectedPlainHashHex)
    {
        return ReadRawJsonRequired(
            NativeMethods.stateset_kernel_audit_decrypt_payload_cnsa2(payloadEncryptedJson, aadHex, recipientKid, pqSeedHex, expectedPlainHashHex),
            nameof(DecryptPayloadCnsa2));
    }

    /// <summary>
    /// Dispose of the commerce instance and release native resources
    /// </summary>
    public void Dispose()
    {
        if (_disposed)
            return;

        if (_handle != IntPtr.Zero)
        {
            NativeMethods.stateset_commerce_free(_handle);
            _handle = IntPtr.Zero;
        }

        _disposed = true;
    }
}

/// <summary>
/// Exception thrown when a StateSet operation fails
/// </summary>
public class StateSetException : Exception
{
    public StateSetException(string message) : base(message) { }
    public StateSetException(string message, Exception inner) : base(message, inner) { }
}
