# Binding API Inventory

This page is generated from the language binding manifests and exported package surfaces under `bindings/`.
Do not edit it by hand. Regenerate it with:

```bash
node ./scripts/ci/generate_binding_api_inventory.mjs
```

Machine-readable output lives at `artifacts/compatibility/binding-api-inventory.json`.

## Summary

| Metric | Value |
| --- | --- |
| Binding packages | 10 |
| Detailed surfaces | 5 |
| Ecosystems | 8 |

## Ecosystem Counts

| Ecosystem | Bindings |
| --- | --- |
| Composer | 1 |
| Go modules | 1 |
| Maven | 2 |
| npm | 2 |
| NuGet | 1 |
| PyPI | 1 |
| RubyGems | 1 |
| SwiftPM | 1 |

## Binding Overview

| Language | Ecosystem | Package | Version | Coverage | Summary |
| --- | --- | --- | --- | --- | --- |
| .NET | NuGet | `StateSet.Embedded` | `2.8.0` | `detailed` | 245 API methods |
| Go | Go modules | `github.com/stateset/stateset-icommerce/bindings/go/stateset` | — | `detailed` | 1267 API methods |
| Java | Maven | `com.stateset:embedded` | `2.8.0` | `package-manifest` | manifest coverage |
| Kotlin | Maven | `com.stateset:embedded-kotlin` | `2.8.0` | `package-manifest` | manifest coverage |
| Node.js | npm | `@stateset/embedded` | `2.8.0` | `detailed` | 12 export entrypoints |
| PHP | Composer | `stateset/embedded` | `2.8.0` | `package-manifest` | manifest coverage |
| Python | PyPI | `stateset-embedded` | `2.8.0` | `detailed` | 398 public symbols |
| Ruby | RubyGems | `stateset_embedded` | `2.8.0` | `package-manifest` | manifest coverage |
| Swift | SwiftPM | `StateSet` | — | `detailed` | 71 API methods |
| WASM | npm | `@stateset/embedded-wasm` | `2.8.0` | `package-manifest` | manifest coverage |

## Node.js Exports

| Subpath | Runtime entry | Types entry |
| --- | --- | --- |
| `.` | `./index.js` | `./index.d.ts` |
| `./agent-toolkit` | `./agent-toolkit.mjs` | `./agent-toolkit.d.ts` |
| `./canonical-json` | `./canonical-json.mjs` | `./canonical-json.d.ts` |
| `./economic-budget` | `./economic-budget.mjs` | `./economic-budget.d.ts` |
| `./generic` | `./generic.mjs` | `./generic.d.ts` |
| `./langchain` | `./langchain.mjs` | `./langchain.d.ts` |
| `./native-toolkit` | `./native-toolkit.mjs` | `./native-toolkit.d.ts` |
| `./openai` | `./openai.mjs` | `./openai.d.ts` |
| `./package.json` | `./package.json` | — |
| `./purchase-runtime` | `./purchase-runtime.mjs` | `./purchase-runtime.d.ts` |
| `./vercel-ai` | `./vercel-ai.mjs` | `./vercel-ai.d.ts` |
| `./webmcp` | `./webmcp.mjs` | `./webmcp.d.ts` |

## Go Surface Summary

| Metric | Value |
| --- | --- |
| Exported types | 730 |
| API types | 72 |
| Root accessors | 86 |
| API methods | 1267 |

## Go Exported Types

| Type |
| --- |
| `A2AAgentMessage` |
| `A2AAgentMessageFilter` |
| `A2ACreditEntry` |
| `A2ACreditMovementInput` |
| `A2ACreditMovementResult` |
| `A2ACreditTerms` |
| `A2ACreditTermsFilter` |
| `A2APurchase` |
| `A2APurchaseFilter` |
| `A2AQuote` |
| `A2AQuoteFilter` |
| `AccountsPayableAPI` |
| `AccountsReceivableAPI` |
| `ActivityLogEntry` |
| `ActivityLogFilter` |
| `ActivityLogsAPI` |
| `AddCartItemInput` |
| `AddCartonInput` |
| `AddCartonItemInput` |
| `AddLotCertificateInput` |
| `Address` |
| `AddShipmentEventInput` |
| `AddWishlistItemInput` |
| `AddWorkOrderMaterialInput` |
| `AdjustBinLevelInput` |
| `AdjustLocationInventoryInput` |
| `AdjustLotInput` |
| `AdjustPointsInput` |
| `AgentCard` |
| `AgentCardFilter` |
| `AgentFeedback` |
| `AgentFeedbackFilter` |
| `AgentFeedbackResponse` |
| `AgentIdentity` |
| `AgentIdentityFilter` |
| `AgentMetadataEntry` |
| `AgentValidationRequest` |
| `AgentValidationResponse` |
| `AgentValidationStatus` |
| `AllocateBackorderInput` |
| `AnalyticsAPI` |
| `AnalyticsDateRange` |
| `AnalyticsQuery` |
| `ApAgingSummary` |
| `ApBatchResult` |
| `ApBill` |
| `ApBillItem` |
| `ApBillPayment` |
| `ApPaymentAllocation` |
| `ApPaymentAllocationInput` |
| `ApPaymentRun` |
| `ApplyCreditMemoInput` |
| `ApplyPaymentToInvoicesInput` |
| `ApplyPrepaymentInput` |
| `ApplyPromotionsRequest` |
| `ApplyVendorCreditInput` |
| `ApprovalsAPI` |
| `ArAgingSummary` |
| `ArCreditMemo` |
| `ArPaymentApplication` |
| `ArWriteOff` |
| `AssetDisposal` |
| `AutoPostingConfig` |
| `Backorder` |
| `BackorderAllocation` |
| `BackorderAPI` |
| `BackorderFilter` |
| `BackorderFulfillment` |
| `BackorderSummary` |
| `BackupManifest` |
| `BackupReport` |
| `BalanceSheet` |
| `BalanceSheetLine` |
| `BatchError` |
| `BatchResult` |
| `BillingCycle` |
| `BillingCycleFilter` |
| `BillOfMaterials` |
| `BinLevel` |
| `BinMovement` |
| `BinReconciliation` |
| `BOMAPI` |
| `BOMComponent` |
| `BomFilter` |
| `BOMStatus` |
| `BoostRule` |
| `BulkSupplierSkuItem` |
| `CancelOrderInput` |
| `CancelSubscriptionInput` |
| `CaptureStockSnapshotInput` |
| `CaptureTopologySnapshotInput` |
| `CardProcessorAccount` |
| `Cart` |
| `CartAddress` |
| `CartFilter` |
| `CartItem` |
| `Carton` |
| `CartonItem` |
| `CartsAPI` |
| `ChangeSerialStatusInput` |
| `Channel` |
| `ChannelFilter` |
| `ChannelProductMapping` |
| `ChannelProductSyncItem` |
| `ChannelsAPI` |
| `CheckoutResult` |
| `ClaimResolution` |
| `ClaimStatus` |
| `CloseBooksReport` |
| `CloseMonthOptions` |
| `CloseMonthReport` |
| `CloseMonthStepReport` |
| `CogsRow` |
| `CollectionActivity` |
| `Commerce` |
| `CommerceHealth` |
| `CompaniesAPI` |
| `Company` |
| `CompanyContact` |
| `CompanyPriceOverride` |
| `CompanyShippingAddress` |
| `CompletePickInput` |
| `CompletePutAwayInput` |
| `CompleteShipInput` |
| `ConfirmA2ADeliveryInput` |
| `ConsumeLotInput` |
| `ConversionResult` |
| `ConvertCurrencyInput` |
| `CostAccountingAPI` |
| `CostAdjustment` |
| `CostAdjustmentFilter` |
| `CostLayer` |
| `CostLayerFilter` |
| `CostRollup` |
| `CostTransaction` |
| `CostTransactionFilter` |
| `CostVariance` |
| `CostVarianceFilter` |
| `CouponCode` |
| `CreateA2ACreditTermsInput` |
| `CreateA2APurchaseInput` |
| `CreateA2AQuoteInput` |
| `CreateAgentCardInput` |
| `CreateAgentFeedbackInput` |
| `CreateAgentFeedbackResponseInput` |
| `CreateAgentIdentityInput` |
| `CreateAgentValidationRequestInput` |
| `CreateAgentValidationResponseInput` |
| `CreateApBillInput` |
| `CreateApBillItemInput` |
| `CreateApPaymentInput` |
| `CreateApPaymentRunInput` |
| `CreateAutoPostingConfigInput` |
| `CreateBackorderInput` |
| `CreateBomComponentInput` |
| `CreateBomInput` |
| `CreateCartPaymentInput` |
| `CreateChannelInput` |
| `CreateCollectionActivityInput` |
| `CreateCompanyInput` |
| `CreateContactInput` |
| `CreateCostAdjustmentInput` |
| `CreateCostLayerInput` |
| `CreateCouponCodeInput` |
| `CreateCreditAccountInput` |
| `CreateCreditMemoInput` |
| `CreateCustomerAddressInput` |
| `CreateCustomerInput` |
| `CreateCustomObjectInput` |
| `CreateCustomObjectTypeInput` |
| `CreateCycleCountInput` |
| `CreateCycleCountLineInput` |
| `CreateDefectCodeInput` |
| `CreateEdiDocumentInput` |
| `CreateFixedAssetInput` |
| `CreateFraudAssessmentInput` |
| `CreateFraudRuleInput` |
| `CreateFraudSignalInput` |
| `CreateGiftCardInput` |
| `CreateGlAccountInput` |
| `CreateGlPeriodInput` |
| `CreateInboundShipmentInput` |
| `CreateInboundShipmentItemInput` |
| `CreateInspectionInput` |
| `CreateInspectionItemInput` |
| `CreateIntegrationFieldMappingInput` |
| `CreateIntegrationMappingInput` |
| `CreateInvoiceItemInput` |
| `CreateJournalEntryInput` |
| `CreateJournalEntryLineInput` |
| `CreateLocationInput` |
| `CreateLotInput` |
| `CreateLoyaltyProgramInput` |
| `CreateNonConformanceInput` |
| `CreateOrderInput` |
| `CreatePackTaskInput` |
| `CreatePaymentMethodInput` |
| `CreatePaymentObligationInput` |
| `CreatePerformanceObligationInput` |
| `CreatePickTaskInput` |
| `CreatePrepaymentInput` |
| `CreatePriceLevelInput` |
| `CreatePriceScheduleInput` |
| `CreatePrintStationInput` |
| `CreateProductionBatchInput` |
| `CreateProductVariantInput` |
| `CreatePromotionConditionInput` |
| `CreatePromotionInput` |
| `CreatePurchaseOrderItemInput` |
| `CreatePutAwayInput` |
| `CreateQualityHoldInput` |
| `CreateReceiptInput` |
| `CreateReceiptItemInput` |
| `CreateRevenueContractInput` |
| `CreateReviewInput` |
| `CreateRewardInput` |
| `CreateSearchConfigInput` |
| `CreateSegmentInput` |
| `CreateSerialNumberInput` |
| `CreateSerialNumbersBulkInput` |
| `CreateShipmentItemInput` |
| `CreateShippingZoneInput` |
| `CreateShipTaskInput` |
| `CreateStoreCreditInput` |
| `CreateSubscriptionInput` |
| `CreateSubscriptionPlanInput` |
| `CreateSupplierSkuInput` |
| `CreateTaxExemptionInput` |
| `CreateTaxJurisdictionInput` |
| `CreateTaxRateInput` |
| `CreateTransferOrderInput` |
| `CreateTransferOrderItemInput` |
| `CreateUnitClassInput` |
| `CreateUnitConversionRuleInput` |
| `CreateUnitOfMeasureInput` |
| `CreateVendorCreditInput` |
| `CreateVendorReturnInput` |
| `CreateVendorReturnItemInput` |
| `CreateWarehouseBinInput` |
| `CreateWarehouseInput` |
| `CreateWarrantyClaimInput` |
| `CreateWarrantyInput` |
| `CreateWaveInput` |
| `CreateWebhookInput` |
| `CreateWishlistInput` |
| `CreateWorkOrderInput` |
| `CreateWorkOrderTaskInput` |
| `CreateWriteOffInput` |
| `CreateX402PaymentIntentInput` |
| `CreateZoneInput` |
| `CreateZoneShippingMethodInput` |
| `CreditAccount` |
| `CreditAgingBucket` |
| `CreditAgingReportEntry` |
| `CreditAPI` |
| `CreditApplication` |
| `CreditCheckResult` |
| `CreditHold` |
| `CreditTransaction` |
| `Currency` |
| `CurrencyAPI` |
| `Customer` |
| `CustomerAddress` |
| `CustomerArAging` |
| `CustomerArSummary` |
| `CustomerCreditSummary` |
| `CustomerFilter` |
| `CustomerMetrics` |
| `CustomersAPI` |
| `CustomerStatement` |
| `CustomFieldDefinition` |
| `CustomObject` |
| `CustomObjectFilter` |
| `CustomObjectsAPI` |
| `CustomObjectType` |
| `CustomObjectTypeFilter` |
| `CycleCount` |
| `CycleCountFilter` |
| `CycleCountLine` |
| `DefectCode` |
| `DemandForecast` |
| `DepreciationEntry` |
| `DepreciationMethodSpec` |
| `DepreciationSchedule` |
| `DiscoverAgentsInput` |
| `EconomicAgentRuntime` |
| `EdiAggregateSummary` |
| `EdiCount` |
| `EdiDocument` |
| `EdiDocumentFilter` |
| `EdiDocumentsAPI` |
| `EmbeddingStats` |
| `EnqueuePrintJobInput` |
| `Erc8004API` |
| `EventsAPI` |
| `EventSubscription` |
| `ExactConversionResult` |
| `ExchangeRate` |
| `ExchangeRateRecord` |
| `ExportAllResult` |
| `ExportOptions` |
| `ExportReport` |
| `FacetConfig` |
| `FeedbackResponseCountInput` |
| `FeedbackSummary` |
| `FeedbackSummaryInput` |
| `FixedAsset` |
| `FixedAssetsAPI` |
| `FraudAPI` |
| `FraudAssessment` |
| `FraudRule` |
| `FraudSignal` |
| `FulfillBackorderInput` |
| `FulfillmentAPI` |
| `FulfillmentMetrics` |
| `GeneralLedgerAPI` |
| `GenerateStatementInput` |
| `GiftCard` |
| `GiftCardsAPI` |
| `GiftCardTransaction` |
| `GlAccount` |
| `GlAccountBatchResult` |
| `GlPeriod` |
| `ImportOptions` |
| `ImportReport` |
| `InboundShipment` |
| `InboundShipmentFilter` |
| `InboundShipmentItem` |
| `InboundShipmentsAPI` |
| `IncomeStatement` |
| `IncomeStatementLine` |
| `IngestLineItemInput` |
| `IngestOrderInput` |
| `Inspection` |
| `InspectionFilter` |
| `InspectionItem` |
| `IntegrationFieldMapping` |
| `IntegrationFieldMappingFilter` |
| `IntegrationFieldMappingsAPI` |
| `IntegrationMapping` |
| `IntegrationMappingFilter` |
| `IntegrationMappingsAPI` |
| `InventoryAPI` |
| `InventoryFilter` |
| `InventoryHealth` |
| `InventoryItem` |
| `InventoryMovement` |
| `InventoryReservation` |
| `InventoryTransaction` |
| `InventoryValuation` |
| `Invoice` |
| `InvoiceFilter` |
| `InvoiceItem` |
| `InvoicesAPI` |
| `InvoiceStatus` |
| `InvoiceType` |
| `IssueCostLayersInput` |
| `ItemCost` |
| `ItemCostFilter` |
| `JournalEntry` |
| `JournalEntryLine` |
| `KernelAuditAPI` |
| `KernelOutboxHealth` |
| `LocationFilter` |
| `LocationInventory` |
| `LocationInventoryFilter` |
| `LocationMovement` |
| `LocationStock` |
| `Lot` |
| `LotCertificate` |
| `LotFilter` |
| `LotGenealogyLink` |
| `LotLocation` |
| `LotsAPI` |
| `LotTransaction` |
| `LowStockItem` |
| `LoyaltyAccount` |
| `LoyaltyAPI` |
| `LoyaltyProgram` |
| `LoyaltyTier` |
| `LoyaltyTransaction` |
| `MaintenanceAPI` |
| `MappingLookup` |
| `MapPurgatoryLineInput` |
| `MergeLotsInput` |
| `MetricsSnapshot` |
| `MoveBetweenBinsInput` |
| `MoveInventoryInput` |
| `MovementFilter` |
| `MoveSerialInput` |
| `NonConformance` |
| `NonConformanceFilter` |
| `Order` |
| `OrderFilter` |
| `OrderItem` |
| `OrderLineItem` |
| `OrdersAPI` |
| `OrderStatus` |
| `OrderStatusBreakdown` |
| `OutboxAPI` |
| `PackTask` |
| `PackTaskFilter` |
| `PaidMembershipRenewalInput` |
| `PairStationResult` |
| `PauseSubscriptionInput` |
| `PayApBillInput` |
| `Payment` |
| `PaymentApplicationLineInput` |
| `PaymentFilter` |
| `PaymentMethod` |
| `PaymentObligation` |
| `PaymentObligationDashboard` |
| `PaymentObligationFilter` |
| `PaymentObligationsAPI` |
| `PaymentsAPI` |
| `PaymentTerms` |
| `PerformanceObligation` |
| `PickTask` |
| `PickTaskFilter` |
| `PlaceCreditHoldInput` |
| `Prepayment` |
| `PrepaymentApplication` |
| `PrepaymentFilter` |
| `PrepaymentsAPI` |
| `PriceLevel` |
| `PriceLevelEntry` |
| `PriceLevelFilter` |
| `PriceLevelsAPI` |
| `PriceSchedule` |
| `PriceScheduleEntry` |
| `PriceScheduleFilter` |
| `PriceSchedulesAPI` |
| `PrintJob` |
| `PrintJobFilter` |
| `PrintStation` |
| `PrintStationsAPI` |
| `Product` |
| `ProductFilter` |
| `ProductionBatch` |
| `ProductionBatchesAPI` |
| `ProductionBatchFilter` |
| `ProductPerformance` |
| `ProductsAPI` |
| `ProductVariant` |
| `Promotion` |
| `PromotionLineItemInput` |
| `PromotionsAPI` |
| `PromotionUsage` |
| `PromotionUsageFilter` |
| `PurchaseOrder` |
| `PurchaseOrderFilter` |
| `PurchaseOrderItem` |
| `PurchaseOrderLineItem` |
| `PurchaseOrdersAPI` |
| `PurchaseOrderStatus` |
| `PurgatoryAPI` |
| `PurgatoryFilter` |
| `PurgatoryLineItem` |
| `PurgatoryOrder` |
| `PutAway` |
| `PutAwayFilter` |
| `QualityAPI` |
| `QualityHold` |
| `QualityHoldFilter` |
| `QuotedItem` |
| `Receipt` |
| `ReceiptFilter` |
| `ReceiptItem` |
| `ReceiveItemLineInput` |
| `ReceiveItemsInput` |
| `ReceivePurchaseOrderItemInput` |
| `ReceivePurchaseOrderItemsInput` |
| `ReceivingAPI` |
| `RecognitionMethodSpec` |
| `RecordActivityInput` |
| `RecordCostTransactionInput` |
| `RecordCostVarianceInput` |
| `RecordCreditTransactionInput` |
| `RecordCycleCountLineInput` |
| `RecordInspectionResultInput` |
| `RecordPromotionUsageInput` |
| `RedSnapshot` |
| `Refund` |
| `RefundStatus` |
| `ReleaseCreditHoldInput` |
| `ReleaseQualityHoldInput` |
| `RemoveOrderItemInput` |
| `ReservationStatus` |
| `ReserveLotInput` |
| `ReserveSerialNumberInput` |
| `RestoreOptions` |
| `RestoreReport` |
| `Return` |
| `ReturnFilter` |
| `ReturnItem` |
| `ReturnMetrics` |
| `ReturnReason` |
| `ReturnReasonCount` |
| `ReturnsAPI` |
| `ReturnStatus` |
| `RevaluationLine` |
| `RevaluationResult` |
| `RevenueByPeriod` |
| `RevenueContract` |
| `RevenueForecast` |
| `RevenueRecognitionAPI` |
| `RevenueSchedule` |
| `RevenueScheduleEntry` |
| `Review` |
| `ReviewCreditApplicationInput` |
| `ReviewsAPI` |
| `ReviewSummary` |
| `Reward` |
| `RouteCardInput` |
| `RouteCardOutput` |
| `SalesSummary` |
| `SearchConfig` |
| `SearchConfigAPI` |
| `SearchConfigFilter` |
| `SearchField` |
| `Segment` |
| `SegmentMembership` |
| `SegmentRule` |
| `SegmentsAPI` |
| `SelectedProcessor` |
| `SendA2AAgentMessageInput` |
| `SerialFilter` |
| `SerialHistory` |
| `SerialHistoryFilter` |
| `SerialLookupResult` |
| `SerialNumber` |
| `SerialReservation` |
| `SerialsAPI` |
| `SerialValidation` |
| `SetAgentWalletInput` |
| `SetCartPaymentInput` |
| `SetCartShippingInput` |
| `SetExchangeRateInput` |
| `SetItemCostInput` |
| `SetReturnDispositionInput` |
| `Shipment` |
| `ShipmentEvent` |
| `ShipmentFilter` |
| `ShipmentItem` |
| `ShipmentLineInput` |
| `ShipmentsAPI` |
| `ShipmentStatus` |
| `ShippingCarrier` |
| `ShippingCondition` |
| `ShippingRate` |
| `ShippingZone` |
| `ShippingZonesAPI` |
| `ShipTask` |
| `ShipTaskFilter` |
| `SignX402PaymentIntentInput` |
| `SkuBackorderSummary` |
| `SkuCostSummary` |
| `SplitLotInput` |
| `StatementLineItem` |
| `StockLevel` |
| `StockSnapshot` |
| `StockSnapshotFilter` |
| `StockSnapshotLine` |
| `StockSnapshotsAPI` |
| `StoreCredit` |
| `StoreCreditsAPI` |
| `StoreCreditTransaction` |
| `StoreCurrencySettings` |
| `StoredPaymentMethod` |
| `SubmitCreditApplicationInput` |
| `Subscription` |
| `SubscriptionEvent` |
| `SubscriptionPlan` |
| `SubscriptionsAPI` |
| `Supplier` |
| `SupplierApSummary` |
| `SupplierFilter` |
| `SuppliersAPI` |
| `SupplierSku` |
| `SupplierSkuFilter` |
| `SupplierSkusAPI` |
| `SynonymGroup` |
| `TaskStatus` |
| `TaxAddress` |
| `TaxAPI` |
| `TaxBreakdown` |
| `TaxCalculationRequest` |
| `TaxCalculationResult` |
| `TaxExemption` |
| `TaxJurisdiction` |
| `TaxLineItemInput` |
| `TaxRate` |
| `TaxSettings` |
| `ThreeWayMatchLine` |
| `ThreeWayMatchResult` |
| `TimePeriod` |
| `TopCustomer` |
| `TopologySnapshot` |
| `TopologySnapshotFilter` |
| `TopologySnapshotsAPI` |
| `TopProduct` |
| `TopReturnedProduct` |
| `TraceabilityResult` |
| `TraceNode` |
| `TransactionCogsReport` |
| `TransferLotInput` |
| `TransferOrder` |
| `TransferOrderFilter` |
| `TransferOrderItem` |
| `TransferOrdersAPI` |
| `TransferSerialOwnershipInput` |
| `TrialBalance` |
| `TrialBalanceLine` |
| `UnitClass` |
| `UnitConversionRule` |
| `UnitOfMeasure` |
| `UnitOfMeasureFilter` |
| `UnitsOfMeasureAPI` |
| `UpdateAgentCardInput` |
| `UpdateAgentIdentityInput` |
| `UpdateApBillInput` |
| `UpdateBackorderInput` |
| `UpdateBomInput` |
| `UpdateCartInput` |
| `UpdateCartItemInput` |
| `UpdateChannelInput` |
| `UpdateCompanyInput` |
| `UpdateCreditAccountInput` |
| `UpdateCustomerInput` |
| `UpdateCustomObjectInput` |
| `UpdateCustomObjectTypeInput` |
| `UpdateFixedAssetInput` |
| `UpdateFraudRuleInput` |
| `UpdateGiftCardInput` |
| `UpdateGlAccountInput` |
| `UpdateInspectionInput` |
| `UpdateIntegrationFieldMappingInput` |
| `UpdateIntegrationMappingInput` |
| `UpdateInvoiceInput` |
| `UpdateLocationInput` |
| `UpdateLotInput` |
| `UpdateNonConformanceInput` |
| `UpdateOrderInput` |
| `UpdatePaymentInput` |
| `UpdatePriceLevelInput` |
| `UpdatePriceScheduleInput` |
| `UpdateProductInput` |
| `UpdateProductionBatchInput` |
| `UpdatePromotionInput` |
| `UpdatePurchaseOrderInput` |
| `UpdateReceiptInput` |
| `UpdateReturnInput` |
| `UpdateRevenueContractInput` |
| `UpdateReviewInput` |
| `UpdateSearchConfigInput` |
| `UpdateSegmentInput` |
| `UpdateSerialNumberInput` |
| `UpdateShipmentInput` |
| `UpdateShippingZoneInput` |
| `UpdateSubscriptionInput` |
| `UpdateSubscriptionPlanInput` |
| `UpdateSupplierInput` |
| `UpdateSupplierSkuInput` |
| `UpdateTaxSettingsInput` |
| `UpdateWarehouseBinInput` |
| `UpdateWarehouseInput` |
| `UpdateWarrantyClaimInput` |
| `UpdateWarrantyInput` |
| `UpdateWishlistInput` |
| `UpdateWorkOrderInput` |
| `UpdateWorkOrderTaskInput` |
| `UpdateZoneInput` |
| `ValidationSummary` |
| `ValidationSummaryInput` |
| `VectorAPI` |
| `VectorSearchResult` |
| `VendorCredit` |
| `VendorCreditApplication` |
| `VendorCreditFilter` |
| `VendorCreditsAPI` |
| `VendorReturn` |
| `VendorReturnFilter` |
| `VendorReturnItem` |
| `VendorReturnsAPI` |
| `Warehouse` |
| `WarehouseAddress` |
| `WarehouseAPI` |
| `WarehouseBin` |
| `WarehouseBinFilter` |
| `WarehouseFilter` |
| `WarehouseLocation` |
| `WarehouseZone` |
| `WarrantiesAPI` |
| `Warranty` |
| `WarrantyClaim` |
| `WarrantyClaimFilter` |
| `WarrantyFilter` |
| `WarrantyLookupStatus` |
| `WarrantyStatus` |
| `WarrantyType` |
| `Wave` |
| `WaveFilter` |
| `Webhook` |
| `Wishlist` |
| `WishlistItem` |
| `WishlistsAPI` |
| `WorkOrder` |
| `WorkOrderFilter` |
| `WorkOrderMaterial` |
| `WorkOrderPriority` |
| `WorkOrdersAPI` |
| `WorkOrderStatus` |
| `WorkOrderStock` |
| `WorkOrderTask` |
| `X402API` |
| `X402BatchInclusion` |
| `X402CreditAccount` |
| `X402CreditAdjustInput` |
| `X402CreditAdjustmentInput` |
| `X402CreditTransaction` |
| `X402CreditTransactionFilter` |
| `X402PaymentIntent` |
| `X402PaymentIntentFilter` |
| `X402PublicKeyBundle` |
| `X402SignatureBundle` |
| `ZeroCostLine` |
| `ZeroValuationItem` |
| `ZoneShippingMethod` |
| `ZoneShippingRate` |
| `ZoneShippingRateRequest` |

## Go Commerce Accessors

| Accessor |
| --- |
| `AccountsPayable` |
| `AccountsReceivable` |
| `ActivityLogs` |
| `Agent` |
| `Analytics` |
| `ApplyCartPromotions` |
| `Approvals` |
| `Backend` |
| `Backorder` |
| `BeginKernelHostEffect` |
| `BOM` |
| `CalculateCartTax` |
| `Carts` |
| `Channels` |
| `Companies` |
| `CostAccounting` |
| `Credit` |
| `Currency` |
| `Customers` |
| `CustomObjects` |
| `EconomicBudgetStatus` |
| `EdiDocuments` |
| `Erc8004` |
| `Events` |
| `ExecuteKernelCommand` |
| `FinishKernelHostEffect` |
| `FixedAssets` |
| `Fraud` |
| `Fulfillment` |
| `GeneralLedger` |
| `GiftCards` |
| `HealthCheck` |
| `InboundShipments` |
| `IntegrationFieldMappings` |
| `IntegrationMappings` |
| `Inventory` |
| `Invoices` |
| `KernelAudit` |
| `ListEconomicBudgetCommitments` |
| `ListEconomicBudgets` |
| `Lots` |
| `Loyalty` |
| `Maintenance` |
| `MetricsSnapshot` |
| `Orders` |
| `Outbox` |
| `PaymentObligations` |
| `Payments` |
| `Prepayments` |
| `PriceLevels` |
| `PriceSchedules` |
| `PrintStations` |
| `ProductionBatches` |
| `Products` |
| `Promotions` |
| `ProvisionEconomicBudget` |
| `PurchaseOrders` |
| `Purgatory` |
| `Quality` |
| `Receiving` |
| `ReconcileKernelHostEffect` |
| `Returns` |
| `RevenueRecognition` |
| `Reviews` |
| `SearchConfig` |
| `Segments` |
| `Serials` |
| `Shipments` |
| `ShippingZones` |
| `StockSnapshots` |
| `StoreCredits` |
| `Subscriptions` |
| `Suppliers` |
| `SupplierSkus` |
| `Tax` |
| `TopologySnapshots` |
| `TransferOrders` |
| `UnitsOfMeasure` |
| `Vector` |
| `VendorCredits` |
| `VendorReturns` |
| `Warehouse` |
| `Warranties` |
| `Wishlists` |
| `WorkOrders` |
| `X402` |

## Go API Methods

| Receiver | Method |
| --- | --- |
| `AccountsPayableAPI` | `AddBillItem` |
| `AccountsPayableAPI` | `ApproveBill` |
| `AccountsPayableAPI` | `ApproveBillAs` |
| `AccountsPayableAPI` | `ApproveBillWithOverride` |
| `AccountsPayableAPI` | `ApprovePaymentRun` |
| `AccountsPayableAPI` | `CancelBill` |
| `AccountsPayableAPI` | `CancelPaymentRun` |
| `AccountsPayableAPI` | `ClearPayment` |
| `AccountsPayableAPI` | `CountBills` |
| `AccountsPayableAPI` | `CountPayments` |
| `AccountsPayableAPI` | `CreateBill` |
| `AccountsPayableAPI` | `CreateBillsBatch` |
| `AccountsPayableAPI` | `CreatePayment` |
| `AccountsPayableAPI` | `CreatePaymentRun` |
| `AccountsPayableAPI` | `DeleteBill` |
| `AccountsPayableAPI` | `DisputeBill` |
| `AccountsPayableAPI` | `GetAgingSummary` |
| `AccountsPayableAPI` | `GetBill` |
| `AccountsPayableAPI` | `GetBillByNumber` |
| `AccountsPayableAPI` | `GetBillItems` |
| `AccountsPayableAPI` | `GetBillsBatch` |
| `AccountsPayableAPI` | `GetBillsDueSoon` |
| `AccountsPayableAPI` | `GetOverdueBills` |
| `AccountsPayableAPI` | `GetPayment` |
| `AccountsPayableAPI` | `GetPaymentAllocations` |
| `AccountsPayableAPI` | `GetPaymentByNumber` |
| `AccountsPayableAPI` | `GetPaymentRun` |
| `AccountsPayableAPI` | `GetPaymentRunBills` |
| `AccountsPayableAPI` | `GetPaymentsForBill` |
| `AccountsPayableAPI` | `GetSupplierSummary` |
| `AccountsPayableAPI` | `GetTotalOutstanding` |
| `AccountsPayableAPI` | `ListBills` |
| `AccountsPayableAPI` | `ListPaymentRuns` |
| `AccountsPayableAPI` | `ListPayments` |
| `AccountsPayableAPI` | `PayBill` |
| `AccountsPayableAPI` | `ProcessPaymentRun` |
| `AccountsPayableAPI` | `RemoveBillItem` |
| `AccountsPayableAPI` | `ResolveBillDispute` |
| `AccountsPayableAPI` | `ThreeWayMatch` |
| `AccountsPayableAPI` | `UpdateBill` |
| `AccountsPayableAPI` | `VoidPayment` |
| `AccountsReceivableAPI` | `ApplyCreditMemo` |
| `AccountsReceivableAPI` | `ApplyPaymentToInvoices` |
| `AccountsReceivableAPI` | `CreateCreditMemo` |
| `AccountsReceivableAPI` | `CreateWriteOff` |
| `AccountsReceivableAPI` | `GenerateStatement` |
| `AccountsReceivableAPI` | `GetAgingReport` |
| `AccountsReceivableAPI` | `GetAgingSummary` |
| `AccountsReceivableAPI` | `GetAverageDaysToPay` |
| `AccountsReceivableAPI` | `GetCreditMemo` |
| `AccountsReceivableAPI` | `GetCreditMemoByNumber` |
| `AccountsReceivableAPI` | `GetCustomerAging` |
| `AccountsReceivableAPI` | `GetCustomersBatch` |
| `AccountsReceivableAPI` | `GetCustomerSummary` |
| `AccountsReceivableAPI` | `GetDso` |
| `AccountsReceivableAPI` | `GetInvoicesDueForDunning` |
| `AccountsReceivableAPI` | `GetPaymentApplications` |
| `AccountsReceivableAPI` | `GetTotalOutstanding` |
| `AccountsReceivableAPI` | `GetUnappliedCredits` |
| `AccountsReceivableAPI` | `GetWriteOff` |
| `AccountsReceivableAPI` | `ListCollectionActivities` |
| `AccountsReceivableAPI` | `ListCreditMemos` |
| `AccountsReceivableAPI` | `ListWriteOffs` |
| `AccountsReceivableAPI` | `LogCollectionActivity` |
| `AccountsReceivableAPI` | `ReverseWriteOff` |
| `AccountsReceivableAPI` | `SendDunningLetter` |
| `AccountsReceivableAPI` | `UnapplyPayment` |
| `AccountsReceivableAPI` | `UpdateCollectionStatus` |
| `AccountsReceivableAPI` | `VoidCreditMemo` |
| `ActivityLogsAPI` | `Get` |
| `ActivityLogsAPI` | `HistoryForSubject` |
| `ActivityLogsAPI` | `IsSupported` |
| `ActivityLogsAPI` | `List` |
| `ActivityLogsAPI` | `Record` |
| `AnalyticsAPI` | `CustomerMetrics` |
| `AnalyticsAPI` | `DemandForecast` |
| `AnalyticsAPI` | `FulfillmentMetrics` |
| `AnalyticsAPI` | `GetSalesSummary` |
| `AnalyticsAPI` | `GetTopCustomers` |
| `AnalyticsAPI` | `GetTopProducts` |
| `AnalyticsAPI` | `InventoryHealth` |
| `AnalyticsAPI` | `InventoryMovement` |
| `AnalyticsAPI` | `LowStockItems` |
| `AnalyticsAPI` | `OrderStatusBreakdown` |
| `AnalyticsAPI` | `ProductPerformance` |
| `AnalyticsAPI` | `ReturnMetrics` |
| `AnalyticsAPI` | `RevenueByPeriod` |
| `AnalyticsAPI` | `RevenueForecast` |
| `ApprovalsAPI` | `Approve` |
| `ApprovalsAPI` | `Create` |
| `ApprovalsAPI` | `Deny` |
| `ApprovalsAPI` | `EvidenceFor` |
| `ApprovalsAPI` | `ExpireStale` |
| `ApprovalsAPI` | `Get` |
| `ApprovalsAPI` | `GetByIdempotencyKey` |
| `ApprovalsAPI` | `List` |
| `BackorderAPI` | `AllocateBackorder` |
| `BackorderAPI` | `AutoAllocateInventory` |
| `BackorderAPI` | `CancelBackorder` |
| `BackorderAPI` | `ConfirmAllocation` |
| `BackorderAPI` | `CountPending` |
| `BackorderAPI` | `CreateBackorder` |
| `BackorderAPI` | `ExpireAllocations` |
| `BackorderAPI` | `FulfillBackorder` |
| `BackorderAPI` | `GetAllocations` |
| `BackorderAPI` | `GetBackorder` |
| `BackorderAPI` | `GetBackorderByNumber` |
| `BackorderAPI` | `GetBackordersForCustomer` |
| `BackorderAPI` | `GetBackordersForOrder` |
| `BackorderAPI` | `GetBackordersForSKU` |
| `BackorderAPI` | `GetFulfillmentHistory` |
| `BackorderAPI` | `GetOverdueBackorders` |
| `BackorderAPI` | `GetSKUSummary` |
| `BackorderAPI` | `GetSummary` |
| `BackorderAPI` | `ListBackorders` |
| `BackorderAPI` | `ReleaseAllocation` |
| `BackorderAPI` | `UpdateBackorder` |
| `BOMAPI` | `Activate` |
| `BOMAPI` | `AddComponent` |
| `BOMAPI` | `Count` |
| `BOMAPI` | `Create` |
| `BOMAPI` | `CreateDetailed` |
| `BOMAPI` | `Delete` |
| `BOMAPI` | `ForProduct` |
| `BOMAPI` | `Get` |
| `BOMAPI` | `GetByNumber` |
| `BOMAPI` | `GetComponents` |
| `BOMAPI` | `List` |
| `BOMAPI` | `ListFiltered` |
| `BOMAPI` | `RemoveComponent` |
| `BOMAPI` | `Update` |
| `BOMAPI` | `UpdateComponent` |
| `CartsAPI` | `Abandon` |
| `CartsAPI` | `AddItem` |
| `CartsAPI` | `AddLineItem` |
| `CartsAPI` | `ApplyDiscount` |
| `CartsAPI` | `BeginCheckout` |
| `CartsAPI` | `Cancel` |
| `CartsAPI` | `ClearItems` |
| `CartsAPI` | `Complete` |
| `CartsAPI` | `CompleteSettledExternally` |
| `CartsAPI` | `Count` |
| `CartsAPI` | `Create` |
| `CartsAPI` | `Delete` |
| `CartsAPI` | `Expire` |
| `CartsAPI` | `ForCustomer` |
| `CartsAPI` | `Get` |
| `CartsAPI` | `GetAbandoned` |
| `CartsAPI` | `GetByNumber` |
| `CartsAPI` | `GetExpired` |
| `CartsAPI` | `GetItems` |
| `CartsAPI` | `GetShippingRates` |
| `CartsAPI` | `List` |
| `CartsAPI` | `MarkReadyForPayment` |
| `CartsAPI` | `Recalculate` |
| `CartsAPI` | `ReleaseInventory` |
| `CartsAPI` | `RemoveDiscount` |
| `CartsAPI` | `RemoveItem` |
| `CartsAPI` | `ReserveInventory` |
| `CartsAPI` | `SetBillingAddress` |
| `CartsAPI` | `SetPayment` |
| `CartsAPI` | `SetShipping` |
| `CartsAPI` | `SetShippingAddress` |
| `CartsAPI` | `SetTax` |
| `CartsAPI` | `Update` |
| `CartsAPI` | `UpdateItem` |
| `ChannelsAPI` | `Create` |
| `ChannelsAPI` | `Delete` |
| `ChannelsAPI` | `Get` |
| `ChannelsAPI` | `IsSupported` |
| `ChannelsAPI` | `List` |
| `ChannelsAPI` | `ListProductMappings` |
| `ChannelsAPI` | `SetLock` |
| `ChannelsAPI` | `SyncProducts` |
| `ChannelsAPI` | `Update` |
| `CompaniesAPI` | `Create` |
| `CompaniesAPI` | `CreateContact` |
| `CompaniesAPI` | `Delete` |
| `CompaniesAPI` | `Get` |
| `CompaniesAPI` | `GetContact` |
| `CompaniesAPI` | `IsSupported` |
| `CompaniesAPI` | `List` |
| `CompaniesAPI` | `ListAddresses` |
| `CompaniesAPI` | `ListContacts` |
| `CompaniesAPI` | `ListPriceOverrides` |
| `CompaniesAPI` | `Update` |
| `CostAccountingAPI` | `ApplyAdjustment` |
| `CostAccountingAPI` | `ApproveAdjustment` |
| `CostAccountingAPI` | `CalculateRollup` |
| `CostAccountingAPI` | `CloseBooksCheck` |
| `CostAccountingAPI` | `CreateAdjustment` |
| `CostAccountingAPI` | `CreateCostLayer` |
| `CostAccountingAPI` | `GetAdjustment` |
| `CostAccountingAPI` | `GetCostLayer` |
| `CostAccountingAPI` | `GetInventoryValuation` |
| `CostAccountingAPI` | `GetItemCost` |
| `CostAccountingAPI` | `GetLayersRemaining` |
| `CostAccountingAPI` | `GetRollup` |
| `CostAccountingAPI` | `GetSKUCostSummary` |
| `CostAccountingAPI` | `GetTotalInventoryValue` |
| `CostAccountingAPI` | `GetVarianceSummary` |
| `CostAccountingAPI` | `IssueFIFO` |
| `CostAccountingAPI` | `IssueLIFO` |
| `CostAccountingAPI` | `ListAdjustments` |
| `CostAccountingAPI` | `ListCostLayers` |
| `CostAccountingAPI` | `ListCostTransactions` |
| `CostAccountingAPI` | `ListItemCosts` |
| `CostAccountingAPI` | `ListVariances` |
| `CostAccountingAPI` | `RecordCostTransaction` |
| `CostAccountingAPI` | `RecordVariance` |
| `CostAccountingAPI` | `RejectAdjustment` |
| `CostAccountingAPI` | `SetItemCost` |
| `CostAccountingAPI` | `TransactionCOGS` |
| `CostAccountingAPI` | `UpdateAverageCost` |
| `CostAccountingAPI` | `UpdateLastCost` |
| `CreditAPI` | `AdjustCreditLimit` |
| `CreditAPI` | `ApplyPayment` |
| `CreditAPI` | `ChargeCredit` |
| `CreditAPI` | `CheckCredit` |
| `CreditAPI` | `CreateCreditAccount` |
| `CreditAPI` | `GetActiveHolds` |
| `CreditAPI` | `GetAgingReport` |
| `CreditAPI` | `GetApplication` |
| `CreditAPI` | `GetCreditAccount` |
| `CreditAPI` | `GetCreditAccountByCustomer` |
| `CreditAPI` | `GetCustomerSummary` |
| `CreditAPI` | `GetHold` |
| `CreditAPI` | `GetHoldsForOrder` |
| `CreditAPI` | `GetOverLimitCustomers` |
| `CreditAPI` | `ListApplications` |
| `CreditAPI` | `ListCreditAccounts` |
| `CreditAPI` | `ListHolds` |
| `CreditAPI` | `ListTransactions` |
| `CreditAPI` | `PlaceHold` |
| `CreditAPI` | `ReactivateCreditAccount` |
| `CreditAPI` | `RecordTransaction` |
| `CreditAPI` | `ReleaseCreditReservation` |
| `CreditAPI` | `ReleaseHold` |
| `CreditAPI` | `ReserveCredit` |
| `CreditAPI` | `ReviewApplication` |
| `CreditAPI` | `SubmitApplication` |
| `CreditAPI` | `SuspendCreditAccount` |
| `CreditAPI` | `UpdateCreditAccount` |
| `CreditAPI` | `WithdrawApplication` |
| `CurrencyAPI` | `BaseCurrency` |
| `CurrencyAPI` | `Convert` |
| `CurrencyAPI` | `ConvertAmount` |
| `CurrencyAPI` | `ConvertExact` |
| `CurrencyAPI` | `DeleteRate` |
| `CurrencyAPI` | `EnableCurrencies` |
| `CurrencyAPI` | `EnabledCurrencies` |
| `CurrencyAPI` | `Format` |
| `CurrencyAPI` | `GetRate` |
| `CurrencyAPI` | `GetRatesFor` |
| `CurrencyAPI` | `GetSettings` |
| `CurrencyAPI` | `IsEnabled` |
| `CurrencyAPI` | `ListRates` |
| `CurrencyAPI` | `SetBaseCurrency` |
| `CurrencyAPI` | `SetRate` |
| `CurrencyAPI` | `SetRateExact` |
| `CurrencyAPI` | `SetRates` |
| `CurrencyAPI` | `UpdateSettings` |
| `CustomersAPI` | `AddAddress` |
| `CustomersAPI` | `Anonymize` |
| `CustomersAPI` | `Count` |
| `CustomersAPI` | `Create` |
| `CustomersAPI` | `Delete` |
| `CustomersAPI` | `DeleteAddress` |
| `CustomersAPI` | `FindOrCreate` |
| `CustomersAPI` | `Get` |
| `CustomersAPI` | `GetAddresses` |
| `CustomersAPI` | `GetByEmail` |
| `CustomersAPI` | `List` |
| `CustomersAPI` | `SetDefaultAddress` |
| `CustomersAPI` | `Update` |
| `CustomersAPI` | `UpdateAddress` |
| `CustomObjectsAPI` | `CreateObject` |
| `CustomObjectsAPI` | `CreateType` |
| `CustomObjectsAPI` | `DeleteObject` |
| `CustomObjectsAPI` | `DeleteType` |
| `CustomObjectsAPI` | `GetObject` |
| `CustomObjectsAPI` | `GetObjectByHandle` |
| `CustomObjectsAPI` | `GetType` |
| `CustomObjectsAPI` | `GetTypeByHandle` |
| `CustomObjectsAPI` | `ListObjects` |
| `CustomObjectsAPI` | `ListTypes` |
| `CustomObjectsAPI` | `UpdateObject` |
| `CustomObjectsAPI` | `UpdateType` |
| `EdiDocumentsAPI` | `Create` |
| `EdiDocumentsAPI` | `Get` |
| `EdiDocumentsAPI` | `IsSupported` |
| `EdiDocumentsAPI` | `List` |
| `EdiDocumentsAPI` | `SetStatus` |
| `EdiDocumentsAPI` | `Summary` |
| `Erc8004API` | `AgentValidations` |
| `Erc8004API` | `AppendFeedbackResponse` |
| `Erc8004API` | `ClearAgentWallet` |
| `Erc8004API` | `CountIdentities` |
| `Erc8004API` | `DeleteIdentityMetadata` |
| `Erc8004API` | `FeedbackClients` |
| `Erc8004API` | `FeedbackResponseCount` |
| `Erc8004API` | `FeedbackSummary` |
| `Erc8004API` | `GetIdentity` |
| `Erc8004API` | `GetIdentityByWallet` |
| `Erc8004API` | `GetIdentityMetadata` |
| `Erc8004API` | `GiveFeedback` |
| `Erc8004API` | `LastFeedbackIndex` |
| `Erc8004API` | `ListIdentities` |
| `Erc8004API` | `ReadAllFeedback` |
| `Erc8004API` | `ReadFeedback` |
| `Erc8004API` | `RegisterIdentity` |
| `Erc8004API` | `RequestValidation` |
| `Erc8004API` | `RespondValidation` |
| `Erc8004API` | `RevokeFeedback` |
| `Erc8004API` | `SetAgentWallet` |
| `Erc8004API` | `SetIdentityMetadata` |
| `Erc8004API` | `UpdateIdentity` |
| `Erc8004API` | `ValidationStatus` |
| `Erc8004API` | `ValidationSummary` |
| `Erc8004API` | `ValidatorRequests` |
| `EventsAPI` | `EmitEvent` |
| `EventsAPI` | `ListWebhooks` |
| `EventsAPI` | `RegisterWebhook` |
| `EventsAPI` | `RegisterWebhookStrict` |
| `EventsAPI` | `Subscribe` |
| `EventsAPI` | `TryRegisterWebhook` |
| `EventsAPI` | `UnregisterWebhook` |
| `EventsAPI` | `WebhookDeliveries` |
| `FixedAssetsAPI` | `Create` |
| `FixedAssetsAPI` | `Dispose` |
| `FixedAssetsAPI` | `GenerateSchedule` |
| `FixedAssetsAPI` | `Get` |
| `FixedAssetsAPI` | `GetSchedule` |
| `FixedAssetsAPI` | `IsSupported` |
| `FixedAssetsAPI` | `List` |
| `FixedAssetsAPI` | `PlaceInService` |
| `FixedAssetsAPI` | `PostDepreciation` |
| `FixedAssetsAPI` | `Update` |
| `FixedAssetsAPI` | `WriteOff` |
| `FraudAPI` | `CreateAssessment` |
| `FraudAPI` | `CreateRule` |
| `FraudAPI` | `DeleteRule` |
| `FraudAPI` | `GetActiveRules` |
| `FraudAPI` | `GetAssessment` |
| `FraudAPI` | `GetRule` |
| `FraudAPI` | `IsSupported` |
| `FraudAPI` | `ListAssessments` |
| `FraudAPI` | `ListRules` |
| `FraudAPI` | `ReviewAssessment` |
| `FraudAPI` | `UpdateRule` |
| `FulfillmentAPI` | `AddCarton` |
| `FulfillmentAPI` | `AddCartonItem` |
| `FulfillmentAPI` | `AssignPack` |
| `FulfillmentAPI` | `AssignPick` |
| `FulfillmentAPI` | `AssignShip` |
| `FulfillmentAPI` | `CancelPack` |
| `FulfillmentAPI` | `CancelPick` |
| `FulfillmentAPI` | `CancelShip` |
| `FulfillmentAPI` | `CancelWave` |
| `FulfillmentAPI` | `CompletePack` |
| `FulfillmentAPI` | `CompletePick` |
| `FulfillmentAPI` | `CompleteShip` |
| `FulfillmentAPI` | `CompleteWave` |
| `FulfillmentAPI` | `CountPacks` |
| `FulfillmentAPI` | `CountPicks` |
| `FulfillmentAPI` | `CountShips` |
| `FulfillmentAPI` | `CountWaves` |
| `FulfillmentAPI` | `CreatePack` |
| `FulfillmentAPI` | `CreatePick` |
| `FulfillmentAPI` | `CreatePicksForOrder` |
| `FulfillmentAPI` | `CreateShip` |
| `FulfillmentAPI` | `CreateWave` |
| `FulfillmentAPI` | `CreateWavesBatch` |
| `FulfillmentAPI` | `GetCartonItems` |
| `FulfillmentAPI` | `GetCartons` |
| `FulfillmentAPI` | `GetPack` |
| `FulfillmentAPI` | `GetPick` |
| `FulfillmentAPI` | `GetPicksBatch` |
| `FulfillmentAPI` | `GetPicksForOrder` |
| `FulfillmentAPI` | `GetPicksForWave` |
| `FulfillmentAPI` | `GetShip` |
| `FulfillmentAPI` | `GetWave` |
| `FulfillmentAPI` | `GetWaveByNumber` |
| `FulfillmentAPI` | `GetWaveOrders` |
| `FulfillmentAPI` | `IsOrderReadyToPack` |
| `FulfillmentAPI` | `IsOrderReadyToShip` |
| `FulfillmentAPI` | `ListPacks` |
| `FulfillmentAPI` | `ListPicks` |
| `FulfillmentAPI` | `ListShips` |
| `FulfillmentAPI` | `ListWaves` |
| `FulfillmentAPI` | `MarkLabelPrinted` |
| `FulfillmentAPI` | `PrintLabel` |
| `FulfillmentAPI` | `ReleaseWave` |
| `FulfillmentAPI` | `ReportShort` |
| `FulfillmentAPI` | `StartPack` |
| `FulfillmentAPI` | `StartPick` |
| `GeneralLedgerAPI` | `AutoPostBill` |
| `GeneralLedgerAPI` | `AutoPostBillPayment` |
| `GeneralLedgerAPI` | `AutoPostCreditMemo` |
| `GeneralLedgerAPI` | `AutoPostInventoryCost` |
| `GeneralLedgerAPI` | `AutoPostInvoice` |
| `GeneralLedgerAPI` | `AutoPostPaymentReceived` |
| `GeneralLedgerAPI` | `AutoPostWriteOff` |
| `GeneralLedgerAPI` | `CloseMonth` |
| `GeneralLedgerAPI` | `ClosePeriod` |
| `GeneralLedgerAPI` | `CreateAccount` |
| `GeneralLedgerAPI` | `CreateAccountsBatch` |
| `GeneralLedgerAPI` | `CreateJournalEntry` |
| `GeneralLedgerAPI` | `CreateJournalEntryAs` |
| `GeneralLedgerAPI` | `CreatePeriod` |
| `GeneralLedgerAPI` | `DeleteAccount` |
| `GeneralLedgerAPI` | `GetAccount` |
| `GeneralLedgerAPI` | `GetAccountBalance` |
| `GeneralLedgerAPI` | `GetAccountByNumber` |
| `GeneralLedgerAPI` | `GetAccountHierarchy` |
| `GeneralLedgerAPI` | `GetAccountsBatch` |
| `GeneralLedgerAPI` | `GetAccountTransactions` |
| `GeneralLedgerAPI` | `GetAutoPostingConfig` |
| `GeneralLedgerAPI` | `GetBalanceSheet` |
| `GeneralLedgerAPI` | `GetCurrentPeriod` |
| `GeneralLedgerAPI` | `GetIncomeStatement` |
| `GeneralLedgerAPI` | `GetJournalEntry` |
| `GeneralLedgerAPI` | `GetJournalEntryByNumber` |
| `GeneralLedgerAPI` | `GetJournalEntryLines` |
| `GeneralLedgerAPI` | `GetPeriod` |
| `GeneralLedgerAPI` | `GetPeriodForDate` |
| `GeneralLedgerAPI` | `GetTrialBalance` |
| `GeneralLedgerAPI` | `InitializeChartOfAccounts` |
| `GeneralLedgerAPI` | `ListAccounts` |
| `GeneralLedgerAPI` | `ListJournalEntries` |
| `GeneralLedgerAPI` | `ListPeriods` |
| `GeneralLedgerAPI` | `LockPeriod` |
| `GeneralLedgerAPI` | `OpenPeriod` |
| `GeneralLedgerAPI` | `PostJournalEntry` |
| `GeneralLedgerAPI` | `ReclosePeriod` |
| `GeneralLedgerAPI` | `ReopenPeriod` |
| `GeneralLedgerAPI` | `Revalue` |
| `GeneralLedgerAPI` | `ReverseJournalEntry` |
| `GeneralLedgerAPI` | `RunPeriodClose` |
| `GeneralLedgerAPI` | `SetAutoPostingConfig` |
| `GeneralLedgerAPI` | `UpdateAccount` |
| `GeneralLedgerAPI` | `VoidJournalEntry` |
| `GiftCardsAPI` | `Charge` |
| `GiftCardsAPI` | `Create` |
| `GiftCardsAPI` | `Disable` |
| `GiftCardsAPI` | `Get` |
| `GiftCardsAPI` | `GetByCode` |
| `GiftCardsAPI` | `GetTransactions` |
| `GiftCardsAPI` | `IsSupported` |
| `GiftCardsAPI` | `List` |
| `GiftCardsAPI` | `Refund` |
| `GiftCardsAPI` | `Update` |
| `InboundShipmentsAPI` | `Cancel` |
| `InboundShipmentsAPI` | `Create` |
| `InboundShipmentsAPI` | `Get` |
| `InboundShipmentsAPI` | `IsSupported` |
| `InboundShipmentsAPI` | `List` |
| `InboundShipmentsAPI` | `MarkArrived` |
| `InboundShipmentsAPI` | `MarkInTransit` |
| `InboundShipmentsAPI` | `ReceiveLine` |
| `IntegrationFieldMappingsAPI` | `BulkCreate` |
| `IntegrationFieldMappingsAPI` | `BulkDelete` |
| `IntegrationFieldMappingsAPI` | `Create` |
| `IntegrationFieldMappingsAPI` | `Delete` |
| `IntegrationFieldMappingsAPI` | `DistinctGroups` |
| `IntegrationFieldMappingsAPI` | `Get` |
| `IntegrationFieldMappingsAPI` | `IsSupported` |
| `IntegrationFieldMappingsAPI` | `List` |
| `IntegrationFieldMappingsAPI` | `Update` |
| `IntegrationMappingsAPI` | `BulkUpsert` |
| `IntegrationMappingsAPI` | `Create` |
| `IntegrationMappingsAPI` | `Delete` |
| `IntegrationMappingsAPI` | `Get` |
| `IntegrationMappingsAPI` | `IsSupported` |
| `IntegrationMappingsAPI` | `List` |
| `IntegrationMappingsAPI` | `Resolve` |
| `IntegrationMappingsAPI` | `Update` |
| `InventoryAPI` | `Adjust` |
| `InventoryAPI` | `AdjustAtLocation` |
| `InventoryAPI` | `ConfirmReservation` |
| `InventoryAPI` | `CreateItem` |
| `InventoryAPI` | `ExpireReservations` |
| `InventoryAPI` | `FulfillOrderStock` |
| `InventoryAPI` | `GetItem` |
| `InventoryAPI` | `GetItemBySKU` |
| `InventoryAPI` | `GetLevel` |
| `InventoryAPI` | `GetReorderNeeded` |
| `InventoryAPI` | `GetReservation` |
| `InventoryAPI` | `GetTransactions` |
| `InventoryAPI` | `HasStock` |
| `InventoryAPI` | `List` |
| `InventoryAPI` | `ListReservationsByReference` |
| `InventoryAPI` | `ReleaseReservation` |
| `InventoryAPI` | `Reserve` |
| `InvoicesAPI` | `AddItem` |
| `InvoicesAPI` | `Count` |
| `InvoicesAPI` | `Create` |
| `InvoicesAPI` | `CustomerBalance` |
| `InvoicesAPI` | `Dispute` |
| `InvoicesAPI` | `ForCustomer` |
| `InvoicesAPI` | `ForOrder` |
| `InvoicesAPI` | `Get` |
| `InvoicesAPI` | `GetByNumber` |
| `InvoicesAPI` | `GetItems` |
| `InvoicesAPI` | `GetOverdue` |
| `InvoicesAPI` | `List` |
| `InvoicesAPI` | `MarkViewed` |
| `InvoicesAPI` | `Recalculate` |
| `InvoicesAPI` | `RecordPayment` |
| `InvoicesAPI` | `RemoveItem` |
| `InvoicesAPI` | `Send` |
| `InvoicesAPI` | `Update` |
| `InvoicesAPI` | `UpdateItem` |
| `InvoicesAPI` | `Void` |
| `InvoicesAPI` | `WriteOff` |
| `KernelAuditAPI` | `AnchorPqFinalityCheckpoint` |
| `KernelAuditAPI` | `Checkpoint` |
| `KernelAuditAPI` | `ExportBundle` |
| `KernelAuditAPI` | `ExportSignedStateProof` |
| `KernelAuditAPI` | `ExportSignedStateProofHybridSha384` |
| `KernelAuditAPI` | `ExportSignedStateProofMlDsa87` |
| `KernelAuditAPI` | `ExportSignedStateProofMlDsa87Sha384` |
| `KernelAuditAPI` | `ExportStateProof` |
| `KernelAuditAPI` | `ListPqFinalityCheckpoints` |
| `KernelAuditAPI` | `SignedCheckpoint` |
| `KernelAuditAPI` | `SignedCheckpointEd25519Hex` |
| `KernelAuditAPI` | `SignedCheckpointHybridSha384` |
| `KernelAuditAPI` | `SignedCheckpointMlDsa87Sha384` |
| `KernelAuditAPI` | `VerifyChain` |
| `KernelAuditAPI` | `VerifyCheckpoint` |
| `LotsAPI` | `AddCertificate` |
| `LotsAPI` | `Adjust` |
| `LotsAPI` | `ConfirmReservation` |
| `LotsAPI` | `Consume` |
| `LotsAPI` | `Count` |
| `LotsAPI` | `Create` |
| `LotsAPI` | `CreateBatch` |
| `LotsAPI` | `Delete` |
| `LotsAPI` | `DeleteCertificate` |
| `LotsAPI` | `ExpireLots` |
| `LotsAPI` | `Get` |
| `LotsAPI` | `GetActiveLots` |
| `LotsAPI` | `GetAvailableLotsForSKU` |
| `LotsAPI` | `GetBatch` |
| `LotsAPI` | `GetByNumber` |
| `LotsAPI` | `GetCertificates` |
| `LotsAPI` | `GetChildren` |
| `LotsAPI` | `GetExpiredLots` |
| `LotsAPI` | `GetExpiringLots` |
| `LotsAPI` | `GetLocations` |
| `LotsAPI` | `GetParents` |
| `LotsAPI` | `GetQuantityAtLocation` |
| `LotsAPI` | `GetQuarantined` |
| `LotsAPI` | `GetTransactions` |
| `LotsAPI` | `List` |
| `LotsAPI` | `Merge` |
| `LotsAPI` | `Quarantine` |
| `LotsAPI` | `ReleaseExpiredReservations` |
| `LotsAPI` | `ReleaseQuarantine` |
| `LotsAPI` | `ReleaseReservation` |
| `LotsAPI` | `Reserve` |
| `LotsAPI` | `Split` |
| `LotsAPI` | `Trace` |
| `LotsAPI` | `Transfer` |
| `LotsAPI` | `Update` |
| `LoyaltyAPI` | `AdjustPoints` |
| `LoyaltyAPI` | `CreateProgram` |
| `LoyaltyAPI` | `CreateReward` |
| `LoyaltyAPI` | `DeleteReward` |
| `LoyaltyAPI` | `Enroll` |
| `LoyaltyAPI` | `GetAccount` |
| `LoyaltyAPI` | `GetAccountByCustomer` |
| `LoyaltyAPI` | `GetProgram` |
| `LoyaltyAPI` | `GetReward` |
| `LoyaltyAPI` | `GetTransactions` |
| `LoyaltyAPI` | `IsSupported` |
| `LoyaltyAPI` | `ListAccounts` |
| `LoyaltyAPI` | `ListPrograms` |
| `LoyaltyAPI` | `ListRewards` |
| `MaintenanceAPI` | `BackupTo` |
| `MaintenanceAPI` | `ExportableDomains` |
| `MaintenanceAPI` | `ExportAll` |
| `MaintenanceAPI` | `ExportToFile` |
| `MaintenanceAPI` | `ExportToFileWith` |
| `MaintenanceAPI` | `ImportableDomains` |
| `MaintenanceAPI` | `ImportAll` |
| `MaintenanceAPI` | `ImportFromFile` |
| `MaintenanceAPI` | `RestoreFrom` |
| `MaintenanceAPI` | `SupportsBackup` |
| `OrdersAPI` | `AddItem` |
| `OrdersAPI` | `Cancel` |
| `OrdersAPI` | `CancelWith` |
| `OrdersAPI` | `Count` |
| `OrdersAPI` | `Create` |
| `OrdersAPI` | `CreateFromCart` |
| `OrdersAPI` | `CreateFromCartWithCoupon` |
| `OrdersAPI` | `Delete` |
| `OrdersAPI` | `Deliver` |
| `OrdersAPI` | `Get` |
| `OrdersAPI` | `GetByNumber` |
| `OrdersAPI` | `List` |
| `OrdersAPI` | `ListForCustomer` |
| `OrdersAPI` | `RemoveItem` |
| `OrdersAPI` | `RemoveItemWith` |
| `OrdersAPI` | `Ship` |
| `OrdersAPI` | `ShipLines` |
| `OrdersAPI` | `ShipWithTracking` |
| `OrdersAPI` | `Update` |
| `OrdersAPI` | `UpdateStatus` |
| `OutboxAPI` | `ClaimPending` |
| `OutboxAPI` | `DeadLetters` |
| `OutboxAPI` | `DeliveryHealth` |
| `OutboxAPI` | `MarkPublished` |
| `OutboxAPI` | `MarkPublishedBy` |
| `OutboxAPI` | `Pending` |
| `OutboxAPI` | `RecordFailure` |
| `OutboxAPI` | `RecordFailureBy` |
| `OutboxAPI` | `RedriveDeadLetter` |
| `PaymentObligationsAPI` | `Create` |
| `PaymentObligationsAPI` | `Dashboard` |
| `PaymentObligationsAPI` | `Get` |
| `PaymentObligationsAPI` | `IsSupported` |
| `PaymentObligationsAPI` | `LinkBill` |
| `PaymentObligationsAPI` | `List` |
| `PaymentObligationsAPI` | `RecordPayment` |
| `PaymentObligationsAPI` | `SetStatus` |
| `PaymentsAPI` | `Cancel` |
| `PaymentsAPI` | `Complete` |
| `PaymentsAPI` | `CompleteRefund` |
| `PaymentsAPI` | `Count` |
| `PaymentsAPI` | `Create` |
| `PaymentsAPI` | `CreatePaymentMethod` |
| `PaymentsAPI` | `DeletePaymentMethod` |
| `PaymentsAPI` | `ExpireUnstartedAuthorization` |
| `PaymentsAPI` | `Fail` |
| `PaymentsAPI` | `FailRefund` |
| `PaymentsAPI` | `ForInvoice` |
| `PaymentsAPI` | `ForOrder` |
| `PaymentsAPI` | `Get` |
| `PaymentsAPI` | `GetByExternalID` |
| `PaymentsAPI` | `GetByNumber` |
| `PaymentsAPI` | `GetPaymentMethods` |
| `PaymentsAPI` | `GetRefund` |
| `PaymentsAPI` | `GetRefunds` |
| `PaymentsAPI` | `List` |
| `PaymentsAPI` | `MarkProcessing` |
| `PaymentsAPI` | `OpenCapturesForOrder` |
| `PaymentsAPI` | `Refund` |
| `PaymentsAPI` | `RouteCard` |
| `PaymentsAPI` | `SelectedProcessor` |
| `PaymentsAPI` | `SetDefaultPaymentMethod` |
| `PaymentsAPI` | `Update` |
| `PrepaymentsAPI` | `Apply` |
| `PrepaymentsAPI` | `Create` |
| `PrepaymentsAPI` | `Get` |
| `PrepaymentsAPI` | `IsSupported` |
| `PrepaymentsAPI` | `List` |
| `PrepaymentsAPI` | `ListApplications` |
| `PrepaymentsAPI` | `Refund` |
| `PrepaymentsAPI` | `ReverseApplication` |
| `PriceLevelsAPI` | `Create` |
| `PriceLevelsAPI` | `Delete` |
| `PriceLevelsAPI` | `DeleteEntry` |
| `PriceLevelsAPI` | `Get` |
| `PriceLevelsAPI` | `IsSupported` |
| `PriceLevelsAPI` | `List` |
| `PriceLevelsAPI` | `ListEntries` |
| `PriceLevelsAPI` | `SetEntry` |
| `PriceLevelsAPI` | `Update` |
| `PriceSchedulesAPI` | `Create` |
| `PriceSchedulesAPI` | `Delete` |
| `PriceSchedulesAPI` | `DeleteEntry` |
| `PriceSchedulesAPI` | `Get` |
| `PriceSchedulesAPI` | `IsSupported` |
| `PriceSchedulesAPI` | `List` |
| `PriceSchedulesAPI` | `ListEntries` |
| `PriceSchedulesAPI` | `ResolvePrice` |
| `PriceSchedulesAPI` | `SetEntry` |
| `PriceSchedulesAPI` | `Update` |
| `PrintStationsAPI` | `CompleteJob` |
| `PrintStationsAPI` | `EnqueueJob` |
| `PrintStationsAPI` | `GetStation` |
| `PrintStationsAPI` | `IsSupported` |
| `PrintStationsAPI` | `ListJobs` |
| `PrintStationsAPI` | `ListStations` |
| `PrintStationsAPI` | `NextJob` |
| `PrintStationsAPI` | `Pair` |
| `PrintStationsAPI` | `RevokeStation` |
| `ProductionBatchesAPI` | `AddWorkOrders` |
| `ProductionBatchesAPI` | `Create` |
| `ProductionBatchesAPI` | `Delete` |
| `ProductionBatchesAPI` | `Get` |
| `ProductionBatchesAPI` | `IsSupported` |
| `ProductionBatchesAPI` | `List` |
| `ProductionBatchesAPI` | `RemoveWorkOrder` |
| `ProductionBatchesAPI` | `Update` |
| `ProductsAPI` | `Activate` |
| `ProductsAPI` | `AddVariant` |
| `ProductsAPI` | `Archive` |
| `ProductsAPI` | `Count` |
| `ProductsAPI` | `Create` |
| `ProductsAPI` | `Delete` |
| `ProductsAPI` | `DeleteVariant` |
| `ProductsAPI` | `Get` |
| `ProductsAPI` | `GetBySlug` |
| `ProductsAPI` | `GetVariant` |
| `ProductsAPI` | `GetVariantBySKU` |
| `ProductsAPI` | `GetVariants` |
| `ProductsAPI` | `List` |
| `ProductsAPI` | `ListActive` |
| `ProductsAPI` | `Publish` |
| `ProductsAPI` | `Search` |
| `ProductsAPI` | `Update` |
| `ProductsAPI` | `UpdateVariant` |
| `PromotionsAPI` | `Activate` |
| `PromotionsAPI` | `AddCondition` |
| `PromotionsAPI` | `Apply` |
| `PromotionsAPI` | `Create` |
| `PromotionsAPI` | `CreateCoupon` |
| `PromotionsAPI` | `Deactivate` |
| `PromotionsAPI` | `Delete` |
| `PromotionsAPI` | `Get` |
| `PromotionsAPI` | `GetActive` |
| `PromotionsAPI` | `GetByCode` |
| `PromotionsAPI` | `GetCoupon` |
| `PromotionsAPI` | `GetCouponByCode` |
| `PromotionsAPI` | `IsValid` |
| `PromotionsAPI` | `List` |
| `PromotionsAPI` | `ListCoupons` |
| `PromotionsAPI` | `ListUsage` |
| `PromotionsAPI` | `RecordUsage` |
| `PromotionsAPI` | `Update` |
| `PromotionsAPI` | `ValidateCoupon` |
| `PurchaseOrdersAPI` | `Acknowledge` |
| `PurchaseOrdersAPI` | `AddItem` |
| `PurchaseOrdersAPI` | `Approve` |
| `PurchaseOrdersAPI` | `Cancel` |
| `PurchaseOrdersAPI` | `Complete` |
| `PurchaseOrdersAPI` | `Count` |
| `PurchaseOrdersAPI` | `Create` |
| `PurchaseOrdersAPI` | `ForSupplier` |
| `PurchaseOrdersAPI` | `Get` |
| `PurchaseOrdersAPI` | `GetByNumber` |
| `PurchaseOrdersAPI` | `GetItems` |
| `PurchaseOrdersAPI` | `Hold` |
| `PurchaseOrdersAPI` | `List` |
| `PurchaseOrdersAPI` | `Receive` |
| `PurchaseOrdersAPI` | `RemoveItem` |
| `PurchaseOrdersAPI` | `Send` |
| `PurchaseOrdersAPI` | `Submit` |
| `PurchaseOrdersAPI` | `Update` |
| `PurchaseOrdersAPI` | `UpdateItem` |
| `PurgatoryAPI` | `Delete` |
| `PurgatoryAPI` | `Get` |
| `PurgatoryAPI` | `Ingest` |
| `PurgatoryAPI` | `IsSupported` |
| `PurgatoryAPI` | `List` |
| `PurgatoryAPI` | `MapLine` |
| `PurgatoryAPI` | `Post` |
| `QualityAPI` | `CancelNCR` |
| `QualityAPI` | `CloseNCR` |
| `QualityAPI` | `CompleteInspection` |
| `QualityAPI` | `CountActiveHolds` |
| `QualityAPI` | `CountInspections` |
| `QualityAPI` | `CountNCRs` |
| `QualityAPI` | `CreateDefectCode` |
| `QualityAPI` | `CreateHold` |
| `QualityAPI` | `CreateInspection` |
| `QualityAPI` | `CreateNCR` |
| `QualityAPI` | `DeactivateDefectCode` |
| `QualityAPI` | `DeleteInspection` |
| `QualityAPI` | `GetActiveHolds` |
| `QualityAPI` | `GetActiveHoldsForLot` |
| `QualityAPI` | `GetActiveHoldsForSKU` |
| `QualityAPI` | `GetDefectCode` |
| `QualityAPI` | `GetHold` |
| `QualityAPI` | `GetInspection` |
| `QualityAPI` | `GetInspectionByNumber` |
| `QualityAPI` | `GetInspectionItems` |
| `QualityAPI` | `GetNCR` |
| `QualityAPI` | `GetNCRByNumber` |
| `QualityAPI` | `GetOpenNCRs` |
| `QualityAPI` | `GetPendingInspections` |
| `QualityAPI` | `ListDefectCodes` |
| `QualityAPI` | `ListHolds` |
| `QualityAPI` | `ListInspections` |
| `QualityAPI` | `ListNCRs` |
| `QualityAPI` | `RecordInspectionResult` |
| `QualityAPI` | `ReleaseHold` |
| `QualityAPI` | `StartInspection` |
| `QualityAPI` | `UpdateInspection` |
| `QualityAPI` | `UpdateNCR` |
| `ReceivingAPI` | `AssignPutAway` |
| `ReceivingAPI` | `CancelPutAway` |
| `ReceivingAPI` | `CancelReceipt` |
| `ReceivingAPI` | `CompletePutAway` |
| `ReceivingAPI` | `CompleteReceiving` |
| `ReceivingAPI` | `CountPutAways` |
| `ReceivingAPI` | `CountReceipts` |
| `ReceivingAPI` | `CreatePutAway` |
| `ReceivingAPI` | `CreateReceipt` |
| `ReceivingAPI` | `CreateReceiptFromPO` |
| `ReceivingAPI` | `CreateReceiptsBatch` |
| `ReceivingAPI` | `DeleteReceipt` |
| `ReceivingAPI` | `GetPendingPutAways` |
| `ReceivingAPI` | `GetPutAway` |
| `ReceivingAPI` | `GetReceipt` |
| `ReceivingAPI` | `GetReceiptByNumber` |
| `ReceivingAPI` | `GetReceiptItems` |
| `ReceivingAPI` | `GetReceiptsBatch` |
| `ReceivingAPI` | `ListPutAways` |
| `ReceivingAPI` | `ListReceipts` |
| `ReceivingAPI` | `ReceiveItems` |
| `ReceivingAPI` | `StartPutAway` |
| `ReceivingAPI` | `StartReceiving` |
| `ReceivingAPI` | `UpdateReceipt` |
| `ReturnsAPI` | `AddTracking` |
| `ReturnsAPI` | `Approve` |
| `ReturnsAPI` | `Cancel` |
| `ReturnsAPI` | `Complete` |
| `ReturnsAPI` | `Count` |
| `ReturnsAPI` | `Create` |
| `ReturnsAPI` | `Get` |
| `ReturnsAPI` | `List` |
| `ReturnsAPI` | `ListForCustomer` |
| `ReturnsAPI` | `ListForOrder` |
| `ReturnsAPI` | `ListPending` |
| `ReturnsAPI` | `MarkReceived` |
| `ReturnsAPI` | `Reject` |
| `ReturnsAPI` | `SetItemDisposition` |
| `ReturnsAPI` | `Update` |
| `RevenueRecognitionAPI` | `CreateContract` |
| `RevenueRecognitionAPI` | `GenerateSchedule` |
| `RevenueRecognitionAPI` | `GetContract` |
| `RevenueRecognitionAPI` | `GetSchedule` |
| `RevenueRecognitionAPI` | `IsSupported` |
| `RevenueRecognitionAPI` | `ListContracts` |
| `RevenueRecognitionAPI` | `ListObligations` |
| `RevenueRecognitionAPI` | `RecognizePeriod` |
| `RevenueRecognitionAPI` | `UpdateContract` |
| `ReviewsAPI` | `Create` |
| `ReviewsAPI` | `Delete` |
| `ReviewsAPI` | `Get` |
| `ReviewsAPI` | `GetSummary` |
| `ReviewsAPI` | `IsSupported` |
| `ReviewsAPI` | `List` |
| `ReviewsAPI` | `MarkHelpful` |
| `ReviewsAPI` | `MarkReported` |
| `ReviewsAPI` | `Update` |
| `SearchConfigAPI` | `Create` |
| `SearchConfigAPI` | `Delete` |
| `SearchConfigAPI` | `Get` |
| `SearchConfigAPI` | `GetActive` |
| `SearchConfigAPI` | `IsSupported` |
| `SearchConfigAPI` | `List` |
| `SearchConfigAPI` | `SetActive` |
| `SearchConfigAPI` | `Update` |
| `SegmentsAPI` | `AddMember` |
| `SegmentsAPI` | `CountMembers` |
| `SegmentsAPI` | `Create` |
| `SegmentsAPI` | `Delete` |
| `SegmentsAPI` | `Get` |
| `SegmentsAPI` | `IsMember` |
| `SegmentsAPI` | `IsSupported` |
| `SegmentsAPI` | `List` |
| `SegmentsAPI` | `ListMembers` |
| `SegmentsAPI` | `RemoveMember` |
| `SegmentsAPI` | `Update` |
| `SerialsAPI` | `Activate` |
| `SerialsAPI` | `CanShip` |
| `SerialsAPI` | `ChangeStatus` |
| `SerialsAPI` | `ConfirmReservation` |
| `SerialsAPI` | `Count` |
| `SerialsAPI` | `Create` |
| `SerialsAPI` | `CreateBatch` |
| `SerialsAPI` | `CreateBulk` |
| `SerialsAPI` | `Delete` |
| `SerialsAPI` | `Get` |
| `SerialsAPI` | `GetAvailable` |
| `SerialsAPI` | `GetBatch` |
| `SerialsAPI` | `GetBatchBySerial` |
| `SerialsAPI` | `GetBySerial` |
| `SerialsAPI` | `GetForCustomer` |
| `SerialsAPI` | `GetForLot` |
| `SerialsAPI` | `GetHistory` |
| `SerialsAPI` | `GetReservation` |
| `SerialsAPI` | `IsAvailable` |
| `SerialsAPI` | `List` |
| `SerialsAPI` | `Lookup` |
| `SerialsAPI` | `MarkReturned` |
| `SerialsAPI` | `MarkShipped` |
| `SerialsAPI` | `MarkSold` |
| `SerialsAPI` | `MoveSerial` |
| `SerialsAPI` | `Quarantine` |
| `SerialsAPI` | `QuarantineForLot` |
| `SerialsAPI` | `ReleaseExpiredReservations` |
| `SerialsAPI` | `ReleaseQuarantine` |
| `SerialsAPI` | `ReleaseQuarantineForLot` |
| `SerialsAPI` | `ReleaseReservation` |
| `SerialsAPI` | `Reserve` |
| `SerialsAPI` | `Scrap` |
| `SerialsAPI` | `TransferOwnership` |
| `SerialsAPI` | `Update` |
| `SerialsAPI` | `Validate` |
| `ShipmentsAPI` | `AddEvent` |
| `ShipmentsAPI` | `AddItem` |
| `ShipmentsAPI` | `AddItemWithVersion` |
| `ShipmentsAPI` | `Cancel` |
| `ShipmentsAPI` | `Count` |
| `ShipmentsAPI` | `Create` |
| `ShipmentsAPI` | `Deliver` |
| `ShipmentsAPI` | `ForOrder` |
| `ShipmentsAPI` | `Get` |
| `ShipmentsAPI` | `GetByNumber` |
| `ShipmentsAPI` | `GetByTracking` |
| `ShipmentsAPI` | `GetEvents` |
| `ShipmentsAPI` | `GetItems` |
| `ShipmentsAPI` | `Hold` |
| `ShipmentsAPI` | `List` |
| `ShipmentsAPI` | `MarkFailed` |
| `ShipmentsAPI` | `MarkInTransit` |
| `ShipmentsAPI` | `MarkOutForDelivery` |
| `ShipmentsAPI` | `MarkProcessing` |
| `ShipmentsAPI` | `MarkReady` |
| `ShipmentsAPI` | `RemoveItem` |
| `ShipmentsAPI` | `RemoveItemWithVersion` |
| `ShipmentsAPI` | `Ship` |
| `ShipmentsAPI` | `Update` |
| `ShippingZonesAPI` | `CalculateRates` |
| `ShippingZonesAPI` | `Create` |
| `ShippingZonesAPI` | `CreateMethod` |
| `ShippingZonesAPI` | `Delete` |
| `ShippingZonesAPI` | `DeleteMethod` |
| `ShippingZonesAPI` | `FindMatchingZones` |
| `ShippingZonesAPI` | `Get` |
| `ShippingZonesAPI` | `GetMethod` |
| `ShippingZonesAPI` | `IsSupported` |
| `ShippingZonesAPI` | `List` |
| `ShippingZonesAPI` | `ListMethods` |
| `ShippingZonesAPI` | `Update` |
| `StockSnapshotsAPI` | `Capture` |
| `StockSnapshotsAPI` | `Delete` |
| `StockSnapshotsAPI` | `Get` |
| `StockSnapshotsAPI` | `InventoryAging` |
| `StockSnapshotsAPI` | `IsSupported` |
| `StockSnapshotsAPI` | `Latest` |
| `StockSnapshotsAPI` | `List` |
| `StoreCreditsAPI` | `Adjust` |
| `StoreCreditsAPI` | `Apply` |
| `StoreCreditsAPI` | `Create` |
| `StoreCreditsAPI` | `Get` |
| `StoreCreditsAPI` | `GetTransactions` |
| `StoreCreditsAPI` | `IsSupported` |
| `StoreCreditsAPI` | `List` |
| `SubscriptionsAPI` | `ActivatePlan` |
| `SubscriptionsAPI` | `ArchivePlan` |
| `SubscriptionsAPI` | `Cancel` |
| `SubscriptionsAPI` | `ClaimDueForBilling` |
| `SubscriptionsAPI` | `CreateBillingCycle` |
| `SubscriptionsAPI` | `CreateClaimedBillingCycle` |
| `SubscriptionsAPI` | `CreatePlan` |
| `SubscriptionsAPI` | `EnrollPaidMembership` |
| `SubscriptionsAPI` | `Get` |
| `SubscriptionsAPI` | `GetActiveCustomerSubscriptions` |
| `SubscriptionsAPI` | `GetActivePlans` |
| `SubscriptionsAPI` | `GetBillingCycle` |
| `SubscriptionsAPI` | `GetByNumber` |
| `SubscriptionsAPI` | `GetCustomerSubscriptions` |
| `SubscriptionsAPI` | `GetDueForBilling` |
| `SubscriptionsAPI` | `GetEvents` |
| `SubscriptionsAPI` | `GetPlan` |
| `SubscriptionsAPI` | `GetPlanByCode` |
| `SubscriptionsAPI` | `GetTrialsEnding` |
| `SubscriptionsAPI` | `IsActive` |
| `SubscriptionsAPI` | `IsInTrial` |
| `SubscriptionsAPI` | `List` |
| `SubscriptionsAPI` | `ListBillingCycles` |
| `SubscriptionsAPI` | `ListPlans` |
| `SubscriptionsAPI` | `MarkCycleFailed` |
| `SubscriptionsAPI` | `MarkCyclePaid` |
| `SubscriptionsAPI` | `Pause` |
| `SubscriptionsAPI` | `RecordPaidRenewal` |
| `SubscriptionsAPI` | `ReleaseBillingClaim` |
| `SubscriptionsAPI` | `Resume` |
| `SubscriptionsAPI` | `SkipNextCycle` |
| `SubscriptionsAPI` | `Subscribe` |
| `SubscriptionsAPI` | `Update` |
| `SubscriptionsAPI` | `UpdateBillingCycleStatus` |
| `SubscriptionsAPI` | `UpdatePlan` |
| `SuppliersAPI` | `Count` |
| `SuppliersAPI` | `Create` |
| `SuppliersAPI` | `Delete` |
| `SuppliersAPI` | `Get` |
| `SuppliersAPI` | `GetByCode` |
| `SuppliersAPI` | `List` |
| `SuppliersAPI` | `Update` |
| `SupplierSkusAPI` | `BulkUpsert` |
| `SupplierSkusAPI` | `Create` |
| `SupplierSkusAPI` | `Delete` |
| `SupplierSkusAPI` | `Get` |
| `SupplierSkusAPI` | `IsSupported` |
| `SupplierSkusAPI` | `List` |
| `SupplierSkusAPI` | `Update` |
| `TaxAPI` | `Calculate` |
| `TaxAPI` | `CalculateForItem` |
| `TaxAPI` | `CreateExemption` |
| `TaxAPI` | `CreateJurisdiction` |
| `TaxAPI` | `CreateRate` |
| `TaxAPI` | `CustomerIsExempt` |
| `TaxAPI` | `CustomerIsExemptOn` |
| `TaxAPI` | `GetCustomerExemptions` |
| `TaxAPI` | `GetEffectiveRate` |
| `TaxAPI` | `GetExemption` |
| `TaxAPI` | `GetJurisdiction` |
| `TaxAPI` | `GetJurisdictionByCode` |
| `TaxAPI` | `GetRate` |
| `TaxAPI` | `GetRatesForAddress` |
| `TaxAPI` | `GetSettings` |
| `TaxAPI` | `IsEnabled` |
| `TaxAPI` | `ListJurisdictions` |
| `TaxAPI` | `ListRates` |
| `TaxAPI` | `SetEnabled` |
| `TaxAPI` | `UpdateSettings` |
| `TaxAPI` | `VerifyExemption` |
| `TopologySnapshotsAPI` | `Capture` |
| `TopologySnapshotsAPI` | `Delete` |
| `TopologySnapshotsAPI` | `Get` |
| `TopologySnapshotsAPI` | `IsSupported` |
| `TopologySnapshotsAPI` | `Latest` |
| `TopologySnapshotsAPI` | `List` |
| `TransferOrdersAPI` | `Cancel` |
| `TransferOrdersAPI` | `CompleteReceiving` |
| `TransferOrdersAPI` | `Create` |
| `TransferOrdersAPI` | `Get` |
| `TransferOrdersAPI` | `IsSupported` |
| `TransferOrdersAPI` | `List` |
| `TransferOrdersAPI` | `ReceiveLine` |
| `TransferOrdersAPI` | `Ship` |
| `UnitsOfMeasureAPI` | `CreateClass` |
| `UnitsOfMeasureAPI` | `CreateRule` |
| `UnitsOfMeasureAPI` | `CreateUOM` |
| `UnitsOfMeasureAPI` | `DeleteClass` |
| `UnitsOfMeasureAPI` | `DeleteRule` |
| `UnitsOfMeasureAPI` | `DeleteUOM` |
| `UnitsOfMeasureAPI` | `IsSupported` |
| `UnitsOfMeasureAPI` | `ListClasses` |
| `UnitsOfMeasureAPI` | `ListRules` |
| `UnitsOfMeasureAPI` | `ListUOMs` |
| `UnitsOfMeasureAPI` | `SetBaseUOM` |
| `VectorAPI` | `Clear` |
| `VectorAPI` | `ClearAll` |
| `VectorAPI` | `Embed` |
| `VectorAPI` | `IndexCustomer` |
| `VectorAPI` | `IndexCustomers` |
| `VectorAPI` | `IndexInventoryItem` |
| `VectorAPI` | `IndexInventoryItems` |
| `VectorAPI` | `IndexOrder` |
| `VectorAPI` | `IndexOrders` |
| `VectorAPI` | `IndexProduct` |
| `VectorAPI` | `IndexProducts` |
| `VectorAPI` | `IsIndexed` |
| `VectorAPI` | `SearchCustomers` |
| `VectorAPI` | `SearchInventory` |
| `VectorAPI` | `SearchOrders` |
| `VectorAPI` | `SearchProducts` |
| `VectorAPI` | `SearchProductsByEmbedding` |
| `VectorAPI` | `Stats` |
| `VectorAPI` | `UnindexCustomer` |
| `VectorAPI` | `UnindexInventoryItem` |
| `VectorAPI` | `UnindexOrder` |
| `VectorAPI` | `UnindexProduct` |
| `VendorCreditsAPI` | `Apply` |
| `VendorCreditsAPI` | `Cancel` |
| `VendorCreditsAPI` | `Create` |
| `VendorCreditsAPI` | `Get` |
| `VendorCreditsAPI` | `IsSupported` |
| `VendorCreditsAPI` | `List` |
| `VendorCreditsAPI` | `ListApplications` |
| `VendorCreditsAPI` | `ReverseApplication` |
| `VendorReturnsAPI` | `Cancel` |
| `VendorReturnsAPI` | `Create` |
| `VendorReturnsAPI` | `Get` |
| `VendorReturnsAPI` | `IsSupported` |
| `VendorReturnsAPI` | `List` |
| `VendorReturnsAPI` | `Process` |
| `VendorReturnsAPI` | `Submit` |
| `WarehouseAPI` | `AdjustBinLevel` |
| `WarehouseAPI` | `AdjustInventory` |
| `WarehouseAPI` | `CancelCycleCount` |
| `WarehouseAPI` | `CompleteCycleCount` |
| `WarehouseAPI` | `CountBins` |
| `WarehouseAPI` | `CountLocations` |
| `WarehouseAPI` | `CountMovements` |
| `WarehouseAPI` | `CountWarehouses` |
| `WarehouseAPI` | `CreateBin` |
| `WarehouseAPI` | `CreateCycleCount` |
| `WarehouseAPI` | `CreateLocation` |
| `WarehouseAPI` | `CreateLocationsBatch` |
| `WarehouseAPI` | `CreateWarehouse` |
| `WarehouseAPI` | `CreateZone` |
| `WarehouseAPI` | `DeleteBin` |
| `WarehouseAPI` | `DeleteLocation` |
| `WarehouseAPI` | `DeleteWarehouse` |
| `WarehouseAPI` | `DeleteZone` |
| `WarehouseAPI` | `GetBin` |
| `WarehouseAPI` | `GetBinByCode` |
| `WarehouseAPI` | `GetBinLevels` |
| `WarehouseAPI` | `GetBinLevelsForSKU` |
| `WarehouseAPI` | `GetCycleCount` |
| `WarehouseAPI` | `GetInventoryForSKU` |
| `WarehouseAPI` | `GetLocation` |
| `WarehouseAPI` | `GetLocationByCode` |
| `WarehouseAPI` | `GetLocationInventory` |
| `WarehouseAPI` | `GetLocationsBatch` |
| `WarehouseAPI` | `GetLocationsForWarehouse` |
| `WarehouseAPI` | `GetMovements` |
| `WarehouseAPI` | `GetPickableLocations` |
| `WarehouseAPI` | `GetReceivableLocations` |
| `WarehouseAPI` | `GetTotalAvailable` |
| `WarehouseAPI` | `GetTotalOnHand` |
| `WarehouseAPI` | `GetWarehouse` |
| `WarehouseAPI` | `GetWarehouseByCode` |
| `WarehouseAPI` | `GetZone` |
| `WarehouseAPI` | `GetZones` |
| `WarehouseAPI` | `ListBins` |
| `WarehouseAPI` | `ListCycleCounts` |
| `WarehouseAPI` | `ListLocationInventory` |
| `WarehouseAPI` | `ListLocations` |
| `WarehouseAPI` | `ListWarehouses` |
| `WarehouseAPI` | `MoveBetweenBins` |
| `WarehouseAPI` | `MoveInventory` |
| `WarehouseAPI` | `ReconcileBins` |
| `WarehouseAPI` | `RecordCycleCounts` |
| `WarehouseAPI` | `StartCycleCount` |
| `WarehouseAPI` | `UpdateBin` |
| `WarehouseAPI` | `UpdateLocation` |
| `WarehouseAPI` | `UpdateWarehouse` |
| `WarehouseAPI` | `UpdateZone` |
| `WarrantiesAPI` | `ApproveClaim` |
| `WarrantiesAPI` | `CancelClaim` |
| `WarrantiesAPI` | `CompleteClaim` |
| `WarrantiesAPI` | `Count` |
| `WarrantiesAPI` | `CountClaims` |
| `WarrantiesAPI` | `Create` |
| `WarrantiesAPI` | `CreateClaim` |
| `WarrantiesAPI` | `CreateClaimDetailed` |
| `WarrantiesAPI` | `CreateDetailed` |
| `WarrantiesAPI` | `DenyClaim` |
| `WarrantiesAPI` | `Expire` |
| `WarrantiesAPI` | `ForCustomer` |
| `WarrantiesAPI` | `ForOrder` |
| `WarrantiesAPI` | `Get` |
| `WarrantiesAPI` | `GetByNumber` |
| `WarrantiesAPI` | `GetBySerial` |
| `WarrantiesAPI` | `GetClaim` |
| `WarrantiesAPI` | `GetClaimByNumber` |
| `WarrantiesAPI` | `GetClaims` |
| `WarrantiesAPI` | `IsValid` |
| `WarrantiesAPI` | `List` |
| `WarrantiesAPI` | `ListClaims` |
| `WarrantiesAPI` | `ListFiltered` |
| `WarrantiesAPI` | `Transfer` |
| `WarrantiesAPI` | `Update` |
| `WarrantiesAPI` | `UpdateClaim` |
| `WarrantiesAPI` | `Void` |
| `WishlistsAPI` | `AddItem` |
| `WishlistsAPI` | `Create` |
| `WishlistsAPI` | `Delete` |
| `WishlistsAPI` | `Get` |
| `WishlistsAPI` | `IsSupported` |
| `WishlistsAPI` | `List` |
| `WishlistsAPI` | `RemoveItem` |
| `WishlistsAPI` | `Update` |
| `WorkOrdersAPI` | `AddMaterial` |
| `WorkOrdersAPI` | `AddTask` |
| `WorkOrdersAPI` | `Cancel` |
| `WorkOrdersAPI` | `Complete` |
| `WorkOrdersAPI` | `CompleteTask` |
| `WorkOrdersAPI` | `ConsumeMaterial` |
| `WorkOrdersAPI` | `Count` |
| `WorkOrdersAPI` | `Create` |
| `WorkOrdersAPI` | `CreateDetailed` |
| `WorkOrdersAPI` | `Delete` |
| `WorkOrdersAPI` | `ForBOM` |
| `WorkOrdersAPI` | `ForProduct` |
| `WorkOrdersAPI` | `Get` |
| `WorkOrdersAPI` | `GetByNumber` |
| `WorkOrdersAPI` | `GetMaterials` |
| `WorkOrdersAPI` | `GetTasks` |
| `WorkOrdersAPI` | `Hold` |
| `WorkOrdersAPI` | `List` |
| `WorkOrdersAPI` | `ListFiltered` |
| `WorkOrdersAPI` | `RemoveTask` |
| `WorkOrdersAPI` | `Resume` |
| `WorkOrdersAPI` | `Start` |
| `WorkOrdersAPI` | `StartTask` |
| `WorkOrdersAPI` | `Update` |
| `WorkOrdersAPI` | `UpdateTask` |
| `X402API` | `AcknowledgeAgentMessage` |
| `X402API` | `ActiveAgents` |
| `X402API` | `ActiveIntentForCart` |
| `X402API` | `AdjustCreditBalance` |
| `X402API` | `AgentsByTrustLevel` |
| `X402API` | `CancelIntent` |
| `X402API` | `ChargeCreditTerms` |
| `X402API` | `ConfirmDelivery` |
| `X402API` | `CountAgents` |
| `X402API` | `CountIntents` |
| `X402API` | `CountPurchases` |
| `X402API` | `CountQuotes` |
| `X402API` | `CreateCartPayment` |
| `X402API` | `CreateCreditTerms` |
| `X402API` | `CreateIntent` |
| `X402API` | `CreatePurchase` |
| `X402API` | `CreateQuote` |
| `X402API` | `CreditAccount` |
| `X402API` | `DebitAccount` |
| `X402API` | `DeleteAgent` |
| `X402API` | `DiscoverAgents` |
| `X402API` | `ExpireStaleIntents` |
| `X402API` | `FailAgentMessage` |
| `X402API` | `GetAgent` |
| `X402API` | `GetAgentByWallet` |
| `X402API` | `GetAgentMessage` |
| `X402API` | `GetCreditAccount` |
| `X402API` | `GetCreditBalance` |
| `X402API` | `GetCreditTerms` |
| `X402API` | `GetIntent` |
| `X402API` | `GetNextNonce` |
| `X402API` | `GetOrCreateCreditAccount` |
| `X402API` | `GetPurchase` |
| `X402API` | `GetPurchaseByNumber` |
| `X402API` | `GetQuote` |
| `X402API` | `GetQuoteByNumber` |
| `X402API` | `HasValidSignature` |
| `X402API` | `IntentsByStatus` |
| `X402API` | `IntentsForCart` |
| `X402API` | `IntentsForOrder` |
| `X402API` | `IsReadyForSettlement` |
| `X402API` | `LinkPurchaseToOrder` |
| `X402API` | `ListAgentMessages` |
| `X402API` | `ListAgents` |
| `X402API` | `ListCreditTerms` |
| `X402API` | `ListCreditTermsEntries` |
| `X402API` | `ListCreditTransactions` |
| `X402API` | `ListIntents` |
| `X402API` | `ListPurchases` |
| `X402API` | `ListQuotes` |
| `X402API` | `MarkBatched` |
| `X402API` | `MarkExpired` |
| `X402API` | `MarkFailed` |
| `X402API` | `MarkSequenced` |
| `X402API` | `MarkSettled` |
| `X402API` | `PendingIntents` |
| `X402API` | `ReactivateAgent` |
| `X402API` | `RecordCreditTermsPayment` |
| `X402API` | `RegisterAgent` |
| `X402API` | `SendAgentMessage` |
| `X402API` | `SettledIntents` |
| `X402API` | `SignedIntents` |
| `X402API` | `SignIntent` |
| `X402API` | `SuspendAgent` |
| `X402API` | `UpdateAgent` |
| `X402API` | `UpdatePurchaseStatus` |
| `X402API` | `UpdateQuoteStatus` |
| `X402API` | `VerifiedAgents` |
| `X402API` | `VerifyAgent` |

## .NET Surface Summary

| Metric | Value |
| --- | --- |
| Public types | 112 |
| API types | 31 |
| Facade properties | 31 |
| API methods | 245 |
| Target frameworks | `net6.0`, `net7.0`, `net8.0` |

## .NET Public Types

| Type |
| --- |
| `AccountsPayableApi` |
| `AccountsReceivableApi` |
| `AnalyticsApi` |
| `ApAgingSummary` |
| `ArAgingSummary` |
| `Backorder` |
| `BackordersApi` |
| `BackorderSummary` |
| `BalanceSheet` |
| `Bill` |
| `BillOfMaterials` |
| `BomApi` |
| `BomComponent` |
| `BomStatus` |
| `Cart` |
| `CartsApi` |
| `ClaimResolution` |
| `ClaimStatus` |
| `ConversionResult` |
| `CostAccountingApi` |
| `Coupon` |
| `CreditAccount` |
| `CreditApi` |
| `CreditCheck` |
| `CreditMemo` |
| `CurrencyApi` |
| `CurrencyCode` |
| `Customer` |
| `CustomersApi` |
| `ExchangeRate` |
| `FulfillmentApi` |
| `GeneralLedgerApi` |
| `GlAccount` |
| `IncomeStatement` |
| `Inspection` |
| `InventoryApi` |
| `InventoryItem` |
| `Invoice` |
| `InvoiceItem` |
| `InvoicesApi` |
| `InvoiceStatus` |
| `ItemCost` |
| `JournalEntry` |
| `Location` |
| `Lot` |
| `LotsApi` |
| `Ncr` |
| `Order` |
| `OrderItem` |
| `OrdersApi` |
| `OrderStatus` |
| `Payment` |
| `PaymentMethod` |
| `PaymentsApi` |
| `PickTask` |
| `Product` |
| `ProductsApi` |
| `ProductVariant` |
| `Promotion` |
| `PromotionsApi` |
| `PurchaseOrder` |
| `PurchaseOrderItem` |
| `PurchaseOrdersApi` |
| `PurchaseOrderStatus` |
| `QualityApi` |
| `QualityHold` |
| `Receipt` |
| `ReceivingApi` |
| `Refund` |
| `RefundStatus` |
| `Return` |
| `ReturnReason` |
| `ReturnsApi` |
| `ReturnStatus` |
| `SalesSummary` |
| `Serial` |
| `SerialsApi` |
| `Shipment` |
| `ShipmentsApi` |
| `ShipmentStatus` |
| `ShippingCarrier` |
| `StateSetCommerce` |
| `StateSetException` |
| `StockLevel` |
| `StoreCurrencySettings` |
| `Subscription` |
| `SubscriptionPlan` |
| `SubscriptionsApi` |
| `Supplier` |
| `SuppliersApi` |
| `TaxApi` |
| `TaxCalculation` |
| `TaxExemption` |
| `TaxJurisdiction` |
| `TaxRate` |
| `TaxSettings` |
| `TimePeriod` |
| `TopCustomer` |
| `TopProduct` |
| `TrialBalance` |
| `Warehouse` |
| `WarehouseApi` |
| `WarrantiesApi` |
| `Warranty` |
| `WarrantyClaim` |
| `WarrantyStatus` |
| `WarrantyType` |
| `Wave` |
| `WorkOrder` |
| `WorkOrderPriority` |
| `WorkOrdersApi` |
| `WorkOrderStatus` |

## .NET Facade Properties

| Property | Type |
| --- | --- |
| `AccountsPayable` | `AccountsPayableApi` |
| `AccountsReceivable` | `AccountsReceivableApi` |
| `Analytics` | `AnalyticsApi` |
| `Backorders` | `BackordersApi` |
| `Bom` | `BomApi` |
| `Carts` | `CartsApi` |
| `CostAccounting` | `CostAccountingApi` |
| `Credit` | `CreditApi` |
| `Currency` | `CurrencyApi` |
| `Customers` | `CustomersApi` |
| `Fulfillment` | `FulfillmentApi` |
| `GeneralLedger` | `GeneralLedgerApi` |
| `Inventory` | `InventoryApi` |
| `Invoices` | `InvoicesApi` |
| `Lots` | `LotsApi` |
| `Orders` | `OrdersApi` |
| `Payments` | `PaymentsApi` |
| `Products` | `ProductsApi` |
| `Promotions` | `PromotionsApi` |
| `PurchaseOrders` | `PurchaseOrdersApi` |
| `Quality` | `QualityApi` |
| `Receiving` | `ReceivingApi` |
| `Returns` | `ReturnsApi` |
| `Serials` | `SerialsApi` |
| `Shipments` | `ShipmentsApi` |
| `Subscriptions` | `SubscriptionsApi` |
| `Suppliers` | `SuppliersApi` |
| `Tax` | `TaxApi` |
| `Warehouse` | `WarehouseApi` |
| `Warranties` | `WarrantiesApi` |
| `WorkOrders` | `WorkOrdersApi` |

## .NET API Methods

| API type | Method |
| --- | --- |
| `AccountsPayableApi` | `ApproveBill` |
| `AccountsPayableApi` | `CancelBill` |
| `AccountsPayableApi` | `CreateBill` |
| `AccountsPayableApi` | `GetAgingSummary` |
| `AccountsPayableApi` | `GetBill` |
| `AccountsPayableApi` | `GetBillByNumber` |
| `AccountsPayableApi` | `GetBillsDueSoon` |
| `AccountsPayableApi` | `GetOverdueBills` |
| `AccountsPayableApi` | `GetTotalOutstanding` |
| `AccountsPayableApi` | `ListBills` |
| `AccountsReceivableApi` | `CreateCreditMemo` |
| `AccountsReceivableApi` | `GetAgingSummary` |
| `AccountsReceivableApi` | `GetCreditMemo` |
| `AccountsReceivableApi` | `GetDso` |
| `AccountsReceivableApi` | `GetTotalOutstanding` |
| `AccountsReceivableApi` | `GetUnappliedCredits` |
| `AccountsReceivableApi` | `ListCreditMemos` |
| `AccountsReceivableApi` | `ListReceivables` |
| `AccountsReceivableApi` | `VoidCreditMemo` |
| `AnalyticsApi` | `GetSalesSummary` |
| `AnalyticsApi` | `GetTopCustomers` |
| `AnalyticsApi` | `GetTopProducts` |
| `AnalyticsApi` | `SalesSummary` |
| `AnalyticsApi` | `TopCustomers` |
| `AnalyticsApi` | `TopProducts` |
| `BackordersApi` | `CancelBackorder` |
| `BackordersApi` | `CountPending` |
| `BackordersApi` | `CreateBackorder` |
| `BackordersApi` | `GetBackorder` |
| `BackordersApi` | `GetBackorderByNumber` |
| `BackordersApi` | `GetBackordersForOrder` |
| `BackordersApi` | `GetBackordersForSku` |
| `BackordersApi` | `GetOverdueBackorders` |
| `BackordersApi` | `GetSummary` |
| `BackordersApi` | `ListBackorders` |
| `BomApi` | `Activate` |
| `BomApi` | `AddComponent` |
| `BomApi` | `Create` |
| `BomApi` | `Get` |
| `BomApi` | `GetComponents` |
| `BomApi` | `List` |
| `CartsApi` | `AddItem` |
| `CartsApi` | `Create` |
| `CartsApi` | `Get` |
| `CostAccountingApi` | `GetItemCost` |
| `CostAccountingApi` | `GetTotalInventoryValue` |
| `CostAccountingApi` | `ListCostEntries` |
| `CostAccountingApi` | `ListItemCosts` |
| `CostAccountingApi` | `SetItemCost` |
| `CostAccountingApi` | `UpdateAverageCost` |
| `CreditApi` | `AdjustCreditLimit` |
| `CreditApi` | `CheckCredit` |
| `CreditApi` | `CreateCreditAccount` |
| `CreditApi` | `GetCreditAccount` |
| `CreditApi` | `GetCreditAccountByCustomer` |
| `CreditApi` | `GetCreditLimit` |
| `CreditApi` | `GetOverLimitCustomers` |
| `CreditApi` | `ListCreditAccounts` |
| `CreditApi` | `ReactivateCreditAccount` |
| `CreditApi` | `SetCreditLimit` |
| `CreditApi` | `SuspendCreditAccount` |
| `CurrencyApi` | `Convert` |
| `CurrencyApi` | `GetRate` |
| `CurrencyApi` | `GetSettings` |
| `CurrencyApi` | `SetRate` |
| `CustomersApi` | `Count` |
| `CustomersApi` | `Create` |
| `CustomersApi` | `Delete` |
| `CustomersApi` | `Get` |
| `CustomersApi` | `List` |
| `FulfillmentApi` | `AssignPick` |
| `FulfillmentApi` | `CancelPick` |
| `FulfillmentApi` | `CancelWave` |
| `FulfillmentApi` | `CompleteWave` |
| `FulfillmentApi` | `CreateWave` |
| `FulfillmentApi` | `GetPick` |
| `FulfillmentApi` | `GetWave` |
| `FulfillmentApi` | `IsOrderReadyToPack` |
| `FulfillmentApi` | `IsOrderReadyToShip` |
| `FulfillmentApi` | `ListPickLists` |
| `FulfillmentApi` | `ListPicks` |
| `FulfillmentApi` | `ListWaves` |
| `FulfillmentApi` | `ReleaseWave` |
| `FulfillmentApi` | `StartPick` |
| `GeneralLedgerApi` | `CreateAccount` |
| `GeneralLedgerApi` | `GetAccount` |
| `GeneralLedgerApi` | `GetAccountBalance` |
| `GeneralLedgerApi` | `GetAccountByNumber` |
| `GeneralLedgerApi` | `GetBalanceSheet` |
| `GeneralLedgerApi` | `GetIncomeStatement` |
| `GeneralLedgerApi` | `GetJournalEntry` |
| `GeneralLedgerApi` | `GetTrialBalance` |
| `GeneralLedgerApi` | `InitializeChartOfAccounts` |
| `GeneralLedgerApi` | `ListAccounts` |
| `GeneralLedgerApi` | `ListJournalEntries` |
| `GeneralLedgerApi` | `PostJournalEntry` |
| `GeneralLedgerApi` | `VoidJournalEntry` |
| `InventoryApi` | `Adjust` |
| `InventoryApi` | `CreateItem` |
| `InventoryApi` | `GetLevel` |
| `InvoicesApi` | `Create` |
| `InvoicesApi` | `Get` |
| `InvoicesApi` | `GetOverdue` |
| `InvoicesApi` | `List` |
| `InvoicesApi` | `RecordPayment` |
| `InvoicesApi` | `Send` |
| `InvoicesApi` | `Void` |
| `LotsApi` | `Create` |
| `LotsApi` | `CreateLot` |
| `LotsApi` | `Get` |
| `LotsApi` | `GetActiveLots` |
| `LotsApi` | `GetByNumber` |
| `LotsApi` | `GetExpiredLots` |
| `LotsApi` | `GetExpiringLots` |
| `LotsApi` | `GetQuarantined` |
| `LotsApi` | `List` |
| `LotsApi` | `ListLots` |
| `LotsApi` | `Quarantine` |
| `LotsApi` | `ReleaseQuarantine` |
| `OrdersApi` | `Cancel` |
| `OrdersApi` | `Create` |
| `OrdersApi` | `Get` |
| `OrdersApi` | `List` |
| `OrdersApi` | `Ship` |
| `OrdersApi` | `UpdateStatus` |
| `PaymentsApi` | `Complete` |
| `PaymentsApi` | `Create` |
| `PaymentsApi` | `Fail` |
| `PaymentsApi` | `Get` |
| `PaymentsApi` | `List` |
| `PaymentsApi` | `Refund` |
| `ProductsApi` | `Create` |
| `ProductsApi` | `Get` |
| `ProductsApi` | `List` |
| `PromotionsApi` | `Activate` |
| `PromotionsApi` | `Create` |
| `PromotionsApi` | `CreateCoupon` |
| `PromotionsApi` | `Deactivate` |
| `PromotionsApi` | `Delete` |
| `PromotionsApi` | `Get` |
| `PromotionsApi` | `GetActive` |
| `PromotionsApi` | `GetByCode` |
| `PromotionsApi` | `GetCouponByCode` |
| `PromotionsApi` | `List` |
| `PromotionsApi` | `ValidateCoupon` |
| `PurchaseOrdersApi` | `Approve` |
| `PurchaseOrdersApi` | `Cancel` |
| `PurchaseOrdersApi` | `Create` |
| `PurchaseOrdersApi` | `Get` |
| `PurchaseOrdersApi` | `List` |
| `PurchaseOrdersApi` | `Send` |
| `PurchaseOrdersApi` | `Submit` |
| `QualityApi` | `CloseNcr` |
| `QualityApi` | `CompleteInspection` |
| `QualityApi` | `CreateHold` |
| `QualityApi` | `CreateInspection` |
| `QualityApi` | `CreateNcr` |
| `QualityApi` | `GetActiveHolds` |
| `QualityApi` | `GetHold` |
| `QualityApi` | `GetInspection` |
| `QualityApi` | `GetNcr` |
| `QualityApi` | `ListHolds` |
| `QualityApi` | `ListInspections` |
| `QualityApi` | `ListNcrs` |
| `QualityApi` | `ReleaseHold` |
| `QualityApi` | `StartInspection` |
| `ReceivingApi` | `CancelReceipt` |
| `ReceivingApi` | `CompleteReceiving` |
| `ReceivingApi` | `CreateReceipt` |
| `ReceivingApi` | `CreateReceiptFromPo` |
| `ReceivingApi` | `GetReceipt` |
| `ReceivingApi` | `GetReceiptByNumber` |
| `ReceivingApi` | `ListReceipts` |
| `ReceivingApi` | `StartReceiving` |
| `ReturnsApi` | `Approve` |
| `ReturnsApi` | `Complete` |
| `ReturnsApi` | `Create` |
| `ReturnsApi` | `Get` |
| `ReturnsApi` | `List` |
| `ReturnsApi` | `Reject` |
| `SerialsApi` | `Create` |
| `SerialsApi` | `Get` |
| `SerialsApi` | `GetAvailable` |
| `SerialsApi` | `GetBySerial` |
| `SerialsApi` | `IsAvailable` |
| `SerialsApi` | `List` |
| `SerialsApi` | `ListSerials` |
| `SerialsApi` | `MarkSold` |
| `SerialsApi` | `Quarantine` |
| `SerialsApi` | `RegisterSerial` |
| `ShipmentsApi` | `Cancel` |
| `ShipmentsApi` | `Create` |
| `ShipmentsApi` | `Deliver` |
| `ShipmentsApi` | `Get` |
| `ShipmentsApi` | `List` |
| `ShipmentsApi` | `Ship` |
| `SubscriptionsApi` | `ActivatePlan` |
| `SubscriptionsApi` | `ArchivePlan` |
| `SubscriptionsApi` | `Cancel` |
| `SubscriptionsApi` | `CreatePlan` |
| `SubscriptionsApi` | `Get` |
| `SubscriptionsApi` | `GetPlan` |
| `SubscriptionsApi` | `List` |
| `SubscriptionsApi` | `ListPlans` |
| `SubscriptionsApi` | `Pause` |
| `SubscriptionsApi` | `Resume` |
| `SubscriptionsApi` | `Subscribe` |
| `SuppliersApi` | `Create` |
| `SuppliersApi` | `Get` |
| `SuppliersApi` | `List` |
| `TaxApi` | `Calculate` |
| `TaxApi` | `CreateExemption` |
| `TaxApi` | `CreateJurisdiction` |
| `TaxApi` | `CreateRate` |
| `TaxApi` | `CustomerIsExempt` |
| `TaxApi` | `GetCustomerExemptions` |
| `TaxApi` | `GetEffectiveRate` |
| `TaxApi` | `GetJurisdiction` |
| `TaxApi` | `GetRate` |
| `TaxApi` | `GetSettings` |
| `TaxApi` | `ListJurisdictions` |
| `TaxApi` | `ListRates` |
| `TaxApi` | `SetEnabled` |
| `WarehouseApi` | `CreateLocation` |
| `WarehouseApi` | `CreateWarehouse` |
| `WarehouseApi` | `GetLocation` |
| `WarehouseApi` | `GetPickableLocations` |
| `WarehouseApi` | `GetTotalAvailable` |
| `WarehouseApi` | `GetWarehouse` |
| `WarehouseApi` | `GetWarehouseByCode` |
| `WarehouseApi` | `ListLocations` |
| `WarehouseApi` | `ListWarehouses` |
| `WarrantiesApi` | `ApproveClaim` |
| `WarrantiesApi` | `CompleteClaim` |
| `WarrantiesApi` | `Create` |
| `WarrantiesApi` | `CreateClaim` |
| `WarrantiesApi` | `DenyClaim` |
| `WarrantiesApi` | `Get` |
| `WarrantiesApi` | `List` |
| `WorkOrdersApi` | `Cancel` |
| `WorkOrdersApi` | `Complete` |
| `WorkOrdersApi` | `Create` |
| `WorkOrdersApi` | `Get` |
| `WorkOrdersApi` | `List` |
| `WorkOrdersApi` | `Start` |

## Python Helper Modules

| Module |
| --- |
| `agent_toolkit` |
| `autogen` |
| `crewai` |
| `generic` |
| `langchain` |
| `openai` |

## Python Public Symbols

| Symbol |
| --- |
| `__version__` |
| `ActivityLogEntry` |
| `ActivityLogs` |
| `AddCartItemInput` |
| `AgentFeedback` |
| `AgentFeedbackResponse` |
| `AgentIdentity` |
| `AgentToolDescriptor` |
| `AgentValidationRequest` |
| `AgentValidationResponse` |
| `AgentValidationStatus` |
| `Analytics` |
| `ApprovalRequest` |
| `Approvals` |
| `ArPaymentApplication` |
| `AssetDisposal` |
| `BackorderAllocation` |
| `BackorderFulfillment` |
| `BackupManifest` |
| `BackupReport` |
| `BalanceSheet` |
| `BillBatchError` |
| `BillBatchResult` |
| `BillItem` |
| `BillPayment` |
| `BinLevel` |
| `BinMovement` |
| `BinReconciliation` |
| `Bom` |
| `BomApi` |
| `BomComponent` |
| `BoostRule` |
| `BoostRuleInput` |
| `CanadianTaxInfo` |
| `CaptureStockLineInput` |
| `Cart` |
| `CartAddress` |
| `CartItem` |
| `Carton` |
| `CartonItem` |
| `Carts` |
| `Channel` |
| `ChannelProductMapping` |
| `ChannelProductSyncItem` |
| `Channels` |
| `CheckoutResult` |
| `CloseBooksReport` |
| `CloseMonthReport` |
| `CloseMonthStep` |
| `CogsRow` |
| `CollectionActivity` |
| `Commerce` |
| `CommerceHealth` |
| `Companies` |
| `Company` |
| `CompanyPriceOverride` |
| `CompanyShippingAddress` |
| `Contact` |
| `ConversionResult` |
| `CostAdjustment` |
| `CostLayer` |
| `CostRollup` |
| `CostTransaction` |
| `CostVariance` |
| `create_autogen_tools` |
| `create_callable_registry` |
| `create_crewai_tools` |
| `create_embedded_agent_toolkit` |
| `create_langchain_tools` |
| `create_openai_tools` |
| `create_tool_descriptors` |
| `CreateBillInput` |
| `CreateBillItemInput` |
| `CreateGlAccountInput` |
| `CreateInspectionItemInput` |
| `CreateIntegrationMappingInput` |
| `CreateInvoiceItemInput` |
| `CreateJournalEntryLineInput` |
| `CreateLocationInput` |
| `CreateLotInput` |
| `CreateOrderItemInput` |
| `CreateProductVariantInput` |
| `CreatePurchaseOrderItemInput` |
| `CreateReceiptInput` |
| `CreateReceiptItemInput` |
| `CreateReturnItemInput` |
| `CreateSerialInput` |
| `CreateWaveInput` |
| `CreditAgingEntry` |
| `CreditApplication` |
| `CreditHold` |
| `CreditTransaction` |
| `CurrencyOperations` |
| `Customer` |
| `CustomerAddress` |
| `CustomerArAging` |
| `CustomerArSummary` |
| `CustomerCreditSummary` |
| `CustomerMetrics` |
| `Customers` |
| `CustomerSearchResult` |
| `CustomerStatement` |
| `CustomFieldDefinition` |
| `CustomFieldDefinitionInput` |
| `CustomObject` |
| `CustomObjectsApi` |
| `CustomObjectType` |
| `CycleCount` |
| `CycleCountLine` |
| `CycleCountLineInput` |
| `CycleCounts` |
| `DefectCode` |
| `DemandForecast` |
| `DepreciationEntry` |
| `DepreciationSchedule` |
| `EconomicAgentRuntime` |
| `EdiCount` |
| `EdiDocument` |
| `EdiDocumentsApi` |
| `EdiSummary` |
| `EmbeddedAgentToolkit` |
| `EmbeddingStats` |
| `Erc8004` |
| `EventSubscription` |
| `ExchangeRate` |
| `execute_openai_tool_call` |
| `execute_openai_tool_calls` |
| `execute_tool` |
| `execute_tool_calls` |
| `ExportAllResult` |
| `ExportReport` |
| `FacetConfig` |
| `FacetConfigInput` |
| `FeedbackSummary` |
| `FixedAsset` |
| `FixedAssets` |
| `FrameworkToolFactory` |
| `Fraud` |
| `FraudAssessment` |
| `FraudRule` |
| `FraudSignal` |
| `FraudSignalInput` |
| `FulfillmentMetrics` |
| `GiftCard` |
| `GiftCards` |
| `GiftCardTransaction` |
| `GlAccountBatchError` |
| `GlAccountBatchResult` |
| `GlPeriod` |
| `ImportReport` |
| `InboundShipment` |
| `InboundShipmentItem` |
| `InboundShipmentItemInput` |
| `InboundShipments` |
| `IncomeStatement` |
| `IngestLineItemInput` |
| `InspectionItem` |
| `IntegrationFieldMapping` |
| `IntegrationFieldMappings` |
| `IntegrationMapping` |
| `IntegrationMappings` |
| `Inventory` |
| `InventoryAgingBucket` |
| `InventoryAgingReport` |
| `InventoryHealth` |
| `InventoryItem` |
| `InventoryMovement` |
| `InventorySearchResult` |
| `InventoryTransaction` |
| `Invoice` |
| `InvoiceItem` |
| `Invoices` |
| `jcs_canonicalize` |
| `KernelAudit` |
| `KernelOutboxEvent` |
| `KernelOutboxHealth` |
| `LocationBatchError` |
| `LocationBatchResult` |
| `LocationInventory` |
| `LocationMovement` |
| `LotBatchError` |
| `LotBatchResult` |
| `LotCertificate` |
| `LotGenealogyLink` |
| `LotLocation` |
| `LotTransaction` |
| `LowStockItem` |
| `Loyalty` |
| `LoyaltyAccount` |
| `LoyaltyProgram` |
| `LoyaltyTier` |
| `LoyaltyTierInput` |
| `LoyaltyTransaction` |
| `MaintenanceApi` |
| `merkle_root` |
| `MetricsSnapshot` |
| `NewIntegrationFieldMapping` |
| `Order` |
| `OrderItem` |
| `Orders` |
| `OrderSearchResult` |
| `OrderStatusBreakdown` |
| `Outbox` |
| `PackTask` |
| `PairStationResult` |
| `payload_plain_hash` |
| `Payment` |
| `PaymentAllocation` |
| `PaymentAllocationInput` |
| `PaymentApplicationLineInput` |
| `PaymentMethod` |
| `PaymentObligation` |
| `PaymentObligationDashboard` |
| `PaymentObligations` |
| `PaymentRun` |
| `Payments` |
| `PerformanceObligation` |
| `PerformanceObligationInput` |
| `Prepayment` |
| `PrepaymentApplication` |
| `Prepayments` |
| `PriceLevel` |
| `PriceLevelEntry` |
| `PriceLevels` |
| `PriceSchedule` |
| `PriceScheduleEntry` |
| `PriceSchedules` |
| `PrintJob` |
| `PrintStation` |
| `PrintStations` |
| `Product` |
| `ProductionBatch` |
| `ProductionBatches` |
| `ProductPerformance` |
| `Products` |
| `ProductSearchResult` |
| `ProductVariant` |
| `PromotionCondition` |
| `PromotionConditionInput` |
| `PromotionLineItemInput` |
| `PurchaseOrder` |
| `PurchaseOrderItem` |
| `PurchaseOrders` |
| `Purgatory` |
| `PurgatoryLineItem` |
| `PurgatoryOrder` |
| `PutAway` |
| `ReceiptBatchError` |
| `ReceiptBatchResult` |
| `ReceiveItemLineInput` |
| `ReceivePurchaseOrderItemInput` |
| `RecordCycleCountLineInput` |
| `RedSnapshot` |
| `Refund` |
| `Reservation` |
| `RestoreReport` |
| `Return` |
| `ReturnItem` |
| `ReturnMetrics` |
| `Returns` |
| `RevaluationLine` |
| `RevaluationResult` |
| `RevenueByPeriod` |
| `RevenueContract` |
| `RevenueForecast` |
| `RevenueRecognition` |
| `RevenueSchedule` |
| `RevenueScheduleEntry` |
| `Review` |
| `Reviews` |
| `ReviewSummary` |
| `Reward` |
| `SalesSummary` |
| `SearchConfig` |
| `SearchConfigs` |
| `SearchField` |
| `SearchFieldInput` |
| `Segment` |
| `SegmentMembership` |
| `SegmentRule` |
| `SegmentRuleInput` |
| `Segments` |
| `SerialBatchError` |
| `SerialBatchResult` |
| `SerialHistory` |
| `SerialLookupResult` |
| `SerialReservation` |
| `SerialValidation` |
| `SetExchangeRateInput` |
| `Shipment` |
| `ShipmentEvent` |
| `ShipmentItem` |
| `ShipmentLineInput` |
| `Shipments` |
| `ShippingCondition` |
| `ShippingRate` |
| `ShippingZone` |
| `ShippingZones` |
| `ShipTask` |
| `SkuBackorderSummary` |
| `SkuCostSummary` |
| `StatementLineItem` |
| `StockLevel` |
| `StockSnapshot` |
| `StockSnapshotLine` |
| `StockSnapshots` |
| `StoreCredit` |
| `StoreCredits` |
| `StoreCreditTransaction` |
| `StoreCurrencySettings` |
| `Supplier` |
| `SupplierApSummary` |
| `SupplierSku` |
| `SupplierSkuBulkItemInput` |
| `SupplierSkus` |
| `SyncAcknowledgement` |
| `SyncConfirmation` |
| `SyncDeadLetter` |
| `SyncEvent` |
| `SyncFullSyncResult` |
| `SyncPullResult` |
| `SyncPushResult` |
| `SyncRejection` |
| `SyncRemoteHead` |
| `SyncRuntime` |
| `SyncSnapshot` |
| `SyncStatus` |
| `SynonymGroup` |
| `SynonymGroupInput` |
| `TaxApi` |
| `TaxCalculationResult` |
| `TaxExemption` |
| `TaxJurisdiction` |
| `TaxLineItemInput` |
| `TaxRate` |
| `TaxSettings` |
| `ThreeWayMatchLine` |
| `ThreeWayMatchResult` |
| `TopCustomer` |
| `TopologySnapshot` |
| `TopologySnapshots` |
| `TopProduct` |
| `TraceabilityResult` |
| `TraceNode` |
| `TransactionCogsReport` |
| `TransferOrder` |
| `TransferOrderItem` |
| `TransferOrderItemInput` |
| `TransferOrders` |
| `UnitClass` |
| `UnitConversionRule` |
| `UnitOfMeasure` |
| `UnitsOfMeasure` |
| `UsStateTaxInfo` |
| `ValidationSummary` |
| `VectorSearch` |
| `VendorCredit` |
| `VendorCreditApplication` |
| `VendorCredits` |
| `VendorReturn` |
| `VendorReturnItem` |
| `VendorReturnItemInput` |
| `VendorReturns` |
| `WarehouseBin` |
| `WarehouseZone` |
| `Warranties` |
| `Warranty` |
| `WarrantyClaim` |
| `WarrantyLookupStatus` |
| `WaveBatchError` |
| `WaveBatchResult` |
| `Webhook` |
| `WebhookDelivery` |
| `Wishlist` |
| `WishlistItem` |
| `Wishlists` |
| `WorkOrder` |
| `WorkOrderMaterial` |
| `WorkOrders` |
| `WorkOrderTask` |
| `WriteOff` |
| `X402AgentCard` |
| `X402AgentMessage` |
| `X402Api` |
| `X402CreditAccount` |
| `X402CreditEntry` |
| `X402CreditTerms` |
| `X402CreditTermsMovement` |
| `X402CreditTransaction` |
| `X402Intent` |
| `X402Purchase` |
| `X402Quote` |
| `X402QuotedItem` |
| `X402QuotedItemInput` |
| `ZeroCostLine` |
| `ZeroValuationItem` |
| `ZoneShippingMethod` |
| `ZoneShippingRate` |

## Swift Surface Summary

| Metric | Value |
| --- | --- |
| Public types | 73 |
| API types | 31 |
| Facade properties | 31 |
| API methods | 71 |
| Targets | `StateSet`, `StateSetC`, `StateSetTests` |

## Swift Public Types

| Type |
| --- |
| `AccountsPayableAPI` |
| `AccountsReceivableAPI` |
| `AnalyticsAPI` |
| `BackordersAPI` |
| `BOMAPI` |
| `Cart` |
| `CartItem` |
| `CartsAPI` |
| `ConversionResult` |
| `CostAccountingAPI` |
| `Coupon` |
| `CreditAPI` |
| `Currency` |
| `CurrencyAPI` |
| `Customer` |
| `CustomersAPI` |
| `ExchangeRate` |
| `FulfillmentAPI` |
| `GeneralLedgerAPI` |
| `GlAccount` |
| `InventoryAPI` |
| `InventoryItem` |
| `InvoicesAPI` |
| `Location` |
| `LotsAPI` |
| `Order` |
| `OrderItem` |
| `OrdersAPI` |
| `OrderStatus` |
| `Payment` |
| `PaymentMethod` |
| `PaymentsAPI` |
| `Product` |
| `ProductsAPI` |
| `ProductVariant` |
| `Promotion` |
| `PromotionsAPI` |
| `PurchaseOrdersAPI` |
| `QualityAPI` |
| `ReceivingAPI` |
| `Refund` |
| `RefundStatus` |
| `Return` |
| `ReturnReason` |
| `ReturnsAPI` |
| `ReturnStatus` |
| `SalesSummary` |
| `SerialsAPI` |
| `Shipment` |
| `ShipmentsAPI` |
| `ShipmentStatus` |
| `ShippingCarrier` |
| `StateSetCommerce` |
| `StateSetError` |
| `StockLevel` |
| `StoreCurrencySettings` |
| `Subscription` |
| `SubscriptionPlan` |
| `SubscriptionsAPI` |
| `SuppliersAPI` |
| `TaxAPI` |
| `TaxCalculation` |
| `TaxExemption` |
| `TaxJurisdiction` |
| `TaxRate` |
| `TaxSettings` |
| `TimePeriod` |
| `TopCustomer` |
| `TopProduct` |
| `Warehouse` |
| `WarehouseAPI` |
| `WarrantiesAPI` |
| `WorkOrdersAPI` |

## Swift Facade Properties

| Property | Type |
| --- | --- |
| `accountsPayable` | `AccountsPayableAPI` |
| `accountsReceivable` | `AccountsReceivableAPI` |
| `analytics` | `AnalyticsAPI` |
| `backorders` | `BackordersAPI` |
| `bom` | `BOMAPI` |
| `carts` | `CartsAPI` |
| `costAccounting` | `CostAccountingAPI` |
| `credit` | `CreditAPI` |
| `currency` | `CurrencyAPI` |
| `customers` | `CustomersAPI` |
| `fulfillment` | `FulfillmentAPI` |
| `generalLedger` | `GeneralLedgerAPI` |
| `inventory` | `InventoryAPI` |
| `invoices` | `InvoicesAPI` |
| `lots` | `LotsAPI` |
| `orders` | `OrdersAPI` |
| `payments` | `PaymentsAPI` |
| `products` | `ProductsAPI` |
| `promotions` | `PromotionsAPI` |
| `purchaseOrders` | `PurchaseOrdersAPI` |
| `quality` | `QualityAPI` |
| `receiving` | `ReceivingAPI` |
| `returns` | `ReturnsAPI` |
| `serials` | `SerialsAPI` |
| `shipments` | `ShipmentsAPI` |
| `subscriptions` | `SubscriptionsAPI` |
| `suppliers` | `SuppliersAPI` |
| `tax` | `TaxAPI` |
| `warehouse` | `WarehouseAPI` |
| `warranties` | `WarrantiesAPI` |
| `workOrders` | `WorkOrdersAPI` |

## Swift API Methods

| API type | Method |
| --- | --- |
| `AnalyticsAPI` | `salesSummary` |
| `AnalyticsAPI` | `topCustomers` |
| `AnalyticsAPI` | `topProducts` |
| `CartsAPI` | `create` |
| `CurrencyAPI` | `convert` |
| `CurrencyAPI` | `getRate` |
| `CurrencyAPI` | `getSettings` |
| `CurrencyAPI` | `setRate` |
| `CustomersAPI` | `create` |
| `CustomersAPI` | `delete` |
| `CustomersAPI` | `get` |
| `CustomersAPI` | `list` |
| `GeneralLedgerAPI` | `createAccount` |
| `GeneralLedgerAPI` | `listAccounts` |
| `InventoryAPI` | `adjust` |
| `InventoryAPI` | `createItem` |
| `InventoryAPI` | `getLevel` |
| `OrdersAPI` | `cancel` |
| `OrdersAPI` | `create` |
| `OrdersAPI` | `get` |
| `OrdersAPI` | `list` |
| `OrdersAPI` | `ship` |
| `OrdersAPI` | `updateStatus` |
| `PaymentsAPI` | `create` |
| `PaymentsAPI` | `get` |
| `PaymentsAPI` | `list` |
| `ProductsAPI` | `create` |
| `ProductsAPI` | `get` |
| `ProductsAPI` | `list` |
| `PromotionsAPI` | `activate` |
| `PromotionsAPI` | `create` |
| `PromotionsAPI` | `createCoupon` |
| `PromotionsAPI` | `deactivate` |
| `PromotionsAPI` | `delete` |
| `PromotionsAPI` | `get` |
| `PromotionsAPI` | `getActive` |
| `PromotionsAPI` | `getByCode` |
| `PromotionsAPI` | `getCouponByCode` |
| `PromotionsAPI` | `list` |
| `PromotionsAPI` | `validateCoupon` |
| `ReturnsAPI` | `approve` |
| `ReturnsAPI` | `complete` |
| `ReturnsAPI` | `create` |
| `ReturnsAPI` | `get` |
| `ReturnsAPI` | `list` |
| `ReturnsAPI` | `reject` |
| `ShipmentsAPI` | `cancel` |
| `ShipmentsAPI` | `create` |
| `ShipmentsAPI` | `deliver` |
| `ShipmentsAPI` | `get` |
| `ShipmentsAPI` | `list` |
| `ShipmentsAPI` | `ship` |
| `SubscriptionsAPI` | `activatePlan` |
| `SubscriptionsAPI` | `archivePlan` |
| `SubscriptionsAPI` | `cancel` |
| `SubscriptionsAPI` | `createPlan` |
| `SubscriptionsAPI` | `get` |
| `SubscriptionsAPI` | `getPlan` |
| `SubscriptionsAPI` | `list` |
| `SubscriptionsAPI` | `listPlans` |
| `SubscriptionsAPI` | `pause` |
| `SubscriptionsAPI` | `resume` |
| `SubscriptionsAPI` | `subscribe` |
| `TaxAPI` | `calculate` |
| `TaxAPI` | `getEffectiveRate` |
| `TaxAPI` | `getSettings` |
| `TaxAPI` | `setEnabled` |
| `WarehouseAPI` | `createWarehouse` |
| `WarehouseAPI` | `getWarehouse` |
| `WarehouseAPI` | `getWarehouseByCode` |
| `WarehouseAPI` | `listWarehouses` |
