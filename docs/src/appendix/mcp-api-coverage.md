# MCP API Coverage

This page is generated from the Node binding surface in `bindings/node/index.d.ts`
and the shared MCP coverage model in `cli/src/coverage/mcp-api-coverage.js`.
Do not edit it by hand. Regenerate it with:

```bash
node ./scripts/ci/generate_mcp_api_coverage.mjs
```

Machine-readable output lives at `artifacts/compatibility/mcp-api-coverage.json`.

## Summary

| Metric | Value |
| --- | --- |
| Domain tool modules | 89 |
| Domain tools | 992 |
| Commerce getters | 69 |
| Mapped getters | 68 |
| Audited classes | 32 |
| Audited methods | 875 |
| Mapped audited methods | 466 |
| Fully covered | no |

## Commerce Getter Coverage

| Getter | Mapped module | Tools |
| --- | --- | --- |
| `accountsPayable` | `accounts-payable` | 22 |
| `accountsReceivable` | `accounts-receivable` | 15 |
| `activityLogs` | `activity-logs` | 5 |
| `analytics` | `analytics` | 14 |
| `backorder` | `backorders` | 20 |
| `backorders` | `backorders` | 20 |
| `bom` | `manufacturing` | 12 |
| `carts` | `carts` | 30 |
| `channels` | `channels` | 8 |
| `companies` | `companies` | 9 |
| `costAccounting` | `cost-accounting` | 5 |
| `credit` | `credit` | 8 |
| `currency` | `currency` | 13 |
| `customObjects` | `custom-objects` | 12 |
| `customers` | `customers` | 11 |
| `cycleCounts` | `cycle-counts` | 7 |
| `ediDocuments` | `edi-documents` | 5 |
| `erc8004` | `erc8004` | 5 |
| `fixedAssets` | `fixed-assets` | 9 |
| `fraud` | `fraud` | 6 |
| `fulfillment` | `fulfillment` | 14 |
| `generalLedger` | `general-ledger` | 26 |
| `giftCards` | `gift-cards` | 7 |
| `identity` | missing | 0 |
| `inboundShipments` | `inbound-shipments` | 8 |
| `integrationFieldMappings` | `integration-field-mappings` | 8 |
| `integrationMappings` | `integration-mappings` | 7 |
| `inventory` | `inventory` | 7 |
| `invoices` | `invoices` | 7 |
| `lots` | `lots` | 11 |
| `loyalty` | `loyalty` | 8 |
| `maintenance` | `maintenance` | 5 |
| `orders` | `orders` | 6 |
| `paymentObligations` | `payment-obligations` | 7 |
| `payments` | `payments` | 20 |
| `prepayments` | `prepayments` | 8 |
| `priceLevels` | `price-levels` | 9 |
| `priceSchedules` | `price-schedules` | 10 |
| `printStations` | `print-stations` | 8 |
| `productionBatches` | `production-batches` | 8 |
| `products` | `products` | 14 |
| `promotions` | `promotions` | 17 |
| `purchaseOrders` | `suppliers` | 12 |
| `purgatory` | `purgatory` | 6 |
| `quality` | `quality` | 15 |
| `receiving` | `receiving` | 16 |
| `returns` | `returns` | 12 |
| `revenueRecognition` | `revenue-recognition` | 6 |
| `reviews` | `reviews` | 7 |
| `searchConfig` | `search-config` | 7 |
| `segments` | `segments` | 5 |
| `serials` | `serials` | 8 |
| `shipments` | `shipments` | 18 |
| `shippingZones` | `shipping-zones` | 7 |
| `stockSnapshots` | `stock-snapshots` | 5 |
| `storeCredits` | `store-credits` | 5 |
| `subscriptions` | `subscriptions` | 20 |
| `supplierSkus` | `supplier-skus` | 7 |
| `tax` | `tax` | 29 |
| `topologySnapshots` | `topology-snapshots` | 5 |
| `transferOrders` | `transfer-orders` | 8 |
| `unitsOfMeasure` | `units-of-measure` | 10 |
| `vendorCredits` | `vendor-credits` | 8 |
| `vendorReturns` | `vendor-returns` | 6 |
| `warehouse` | `warehouse` | 9 |
| `warranties` | `warranties` | 7 |
| `wishlists` | `wishlists` | 6 |
| `workOrders` | `manufacturing` | 12 |
| `x402` | `x402` | 14 |

## Audited Class Coverage

| Class | Methods | Mapped | Uncovered | Stale mappings | Invalid tool refs |
| --- | --- | --- | --- | --- | --- |
| `AccountsPayable` | 39 | 24 | 15 | 0 | 0 |
| `AccountsReceivable` | 28 | 15 | 13 | 0 | 0 |
| `Analytics` | 14 | 14 | 0 | 0 | 0 |
| `Backorders` | 21 | 21 | 0 | 0 | 0 |
| `Bom` | 13 | 7 | 6 | 0 | 0 |
| `Carts` | 34 | 33 | 1 | 0 | 0 |
| `CostAccounting` | 29 | 5 | 24 | 0 | 0 |
| `Credit` | 29 | 9 | 20 | 0 | 0 |
| `CurrencyOperations` | 17 | 16 | 1 | 0 | 0 |
| `Customers` | 14 | 13 | 1 | 0 | 0 |
| `CustomObjects` | 12 | 12 | 0 | 0 | 0 |
| `Fulfillment` | 46 | 14 | 32 | 0 | 0 |
| `GeneralLedger` | 46 | 28 | 18 | 0 | 0 |
| `Inventory` | 17 | 7 | 10 | 0 | 0 |
| `Invoices` | 22 | 9 | 13 | 0 | 0 |
| `Lots` | 35 | 12 | 23 | 0 | 0 |
| `Orders` | 19 | 11 | 8 | 0 | 0 |
| `Payments` | 27 | 16 | 11 | 0 | 0 |
| `Products` | 17 | 16 | 1 | 0 | 0 |
| `Promotions` | 20 | 20 | 0 | 0 | 0 |
| `PurchaseOrders` | 26 | 13 | 13 | 0 | 0 |
| `Quality` | 33 | 17 | 16 | 0 | 0 |
| `Receiving` | 24 | 18 | 6 | 0 | 0 |
| `Returns` | 15 | 13 | 2 | 0 | 0 |
| `Serials` | 36 | 9 | 27 | 0 | 0 |
| `Shipments` | 23 | 10 | 13 | 0 | 0 |
| `Subscriptions` | 36 | 22 | 14 | 0 | 0 |
| `Tax` | 21 | 18 | 3 | 0 | 0 |
| `Warehouse` | 45 | 10 | 35 | 0 | 0 |
| `Warranties` | 24 | 8 | 16 | 0 | 0 |
| `WorkOrders` | 24 | 9 | 15 | 0 | 0 |
| `X402` | 69 | 17 | 52 | 0 | 0 |

## Uncovered Commerce Getters

- `identity`

## Stale Getter Mappings

None.

## Uncovered Audited Methods

- `AccountsPayable.addBillItem`
- `AccountsPayable.clearPayment`
- `AccountsPayable.countPayments`
- `AccountsPayable.createBillsBatch`
- `AccountsPayable.deleteBill`
- `AccountsPayable.getBillsBatch`
- `AccountsPayable.getPaymentAllocations`
- `AccountsPayable.getPaymentByNumber`
- `AccountsPayable.getPaymentRunBills`
- `AccountsPayable.getPaymentsForBill`
- `AccountsPayable.getSupplierSummary`
- `AccountsPayable.listPayments`
- `AccountsPayable.payBill`
- `AccountsPayable.removeBillItem`
- `AccountsPayable.updateBill`
- `AccountsReceivable.generateStatement`
- `AccountsReceivable.getAgingReport`
- `AccountsReceivable.getAverageDaysToPay`
- `AccountsReceivable.getCreditMemoByNumber`
- `AccountsReceivable.getCustomerAging`
- `AccountsReceivable.getCustomerSummary`
- `AccountsReceivable.getCustomersBatch`
- `AccountsReceivable.getInvoicesDueForDunning`
- `AccountsReceivable.getWriteOff`
- `AccountsReceivable.listCollectionActivities`
- `AccountsReceivable.logCollectionActivity`
- `AccountsReceivable.sendDunningLetter`
- `AccountsReceivable.updateCollectionStatus`
- `Bom.delete`
- `Bom.forProduct`
- `Bom.getByNumber`
- `Bom.removeComponent`
- `Bom.update`
- `Bom.updateComponent`
- `Carts.completeSettledExternally`
- `CostAccounting.applyAdjustment`
- `CostAccounting.approveAdjustment`
- `CostAccounting.calculateRollup`
- `CostAccounting.closeBooksCheck`
- `CostAccounting.createAdjustment`
- `CostAccounting.createCostLayer`
- `CostAccounting.getAdjustment`
- `CostAccounting.getCostLayer`
- `CostAccounting.getInventoryValuation`
- `CostAccounting.getLayersRemaining`
- `CostAccounting.getRollup`
- `CostAccounting.getSkuCostSummary`
- `CostAccounting.getVarianceSummary`
- `CostAccounting.issueFifo`
- `CostAccounting.issueLifo`
- `CostAccounting.listAdjustments`
- `CostAccounting.listCostLayers`
- `CostAccounting.listCostTransactions`
- `CostAccounting.listVariances`
- `CostAccounting.recordCostTransaction`
- `CostAccounting.recordVariance`
- `CostAccounting.rejectAdjustment`
- `CostAccounting.transactionCogs`
- `CostAccounting.updateLastCost`
- `Credit.applyPayment`
- `Credit.chargeCredit`
- `Credit.getActiveHolds`
- `Credit.getAgingReport`
- `Credit.getApplication`
- `Credit.getCustomerSummary`
- `Credit.getHold`
- `Credit.getHoldsForOrder`
- `Credit.listApplications`
- `Credit.listHolds`
- `Credit.listTransactions`
- `Credit.placeHold`
- `Credit.recordTransaction`
- `Credit.releaseCreditReservation`
- `Credit.releaseHold`
- `Credit.reserveCredit`
- `Credit.reviewApplication`
- `Credit.submitApplication`
- `Credit.updateCreditAccount`
- `Credit.withdrawApplication`
- `CurrencyOperations.convertAmount`
- `Customers.anonymize`
- `Fulfillment.addCarton`
- `Fulfillment.addCartonItem`
- `Fulfillment.assignPack`
- `Fulfillment.assignShip`
- `Fulfillment.cancelPack`
- `Fulfillment.cancelShip`
- `Fulfillment.completePack`
- `Fulfillment.completePick`
- `Fulfillment.completeShip`
- `Fulfillment.countPacks`
- `Fulfillment.countPicks`
- `Fulfillment.countShips`
- `Fulfillment.createPack`
- `Fulfillment.createPick`
- `Fulfillment.createPicksForOrder`
- `Fulfillment.createShip`
- `Fulfillment.createWavesBatch`
- `Fulfillment.getCartonItems`
- `Fulfillment.getCartons`
- `Fulfillment.getPack`
- `Fulfillment.getPicksBatch`
- `Fulfillment.getPicksForOrder`
- `Fulfillment.getPicksForWave`
- `Fulfillment.getShip`
- `Fulfillment.getWaveByNumber`
- `Fulfillment.getWaveOrders`
- `Fulfillment.listPacks`
- `Fulfillment.listShips`
- `Fulfillment.markLabelPrinted`
- `Fulfillment.printLabel`
- `Fulfillment.reportShort`
- `Fulfillment.startPack`
- `GeneralLedger.autoPostBill`
- `GeneralLedger.autoPostBillPayment`
- `GeneralLedger.autoPostCreditMemo`
- `GeneralLedger.autoPostInventoryCost`
- `GeneralLedger.autoPostInvoice`
- `GeneralLedger.autoPostPaymentReceived`
- `GeneralLedger.autoPostWriteOff`
- `GeneralLedger.createAccountsBatch`
- `GeneralLedger.deleteAccount`
- `GeneralLedger.getAccountHierarchy`
- `GeneralLedger.getAccountTransactions`
- `GeneralLedger.getAccountsBatch`
- `GeneralLedger.getCurrentPeriod`
- `GeneralLedger.getJournalEntryByNumber`
- `GeneralLedger.getJournalEntryLines`
- `GeneralLedger.getPeriodForDate`
- `GeneralLedger.runPeriodClose`
- `GeneralLedger.updateAccount`
- `Inventory.adjustAtLocation`
- `Inventory.expireReservations`
- `Inventory.getItem`
- `Inventory.getItemBySku`
- `Inventory.getReorderNeeded`
- `Inventory.getReservation`
- `Inventory.getTransactions`
- `Inventory.hasStock`
- `Inventory.list`
- `Inventory.listReservationsByReference`
- `Invoices.addItem`
- `Invoices.customerBalance`
- `Invoices.dispute`
- `Invoices.forCustomer`
- `Invoices.forOrder`
- `Invoices.getByNumber`
- `Invoices.getItems`
- `Invoices.markViewed`
- `Invoices.recalculate`
- `Invoices.removeItem`
- `Invoices.update`
- `Invoices.updateItem`
- `Invoices.writeOff`
- `Lots.addCertificate`
- `Lots.adjust`
- `Lots.confirmReservation`
- `Lots.consume`
- `Lots.createBatch`
- `Lots.delete`
- `Lots.deleteCertificate`
- `Lots.expireLots`
- `Lots.getBatch`
- `Lots.getCertificates`
- `Lots.getChildren`
- `Lots.getLocations`
- `Lots.getParents`
- `Lots.getQuantityAtLocation`
- `Lots.getTransactions`
- `Lots.merge`
- `Lots.releaseExpiredReservations`
- `Lots.releaseReservation`
- `Lots.reserve`
- `Lots.split`
- `Lots.trace`
- `Lots.transfer`
- `Lots.update`
- `Orders.addItem`
- `Orders.cancelWith`
- `Orders.delete`
- `Orders.deliver`
- `Orders.listForCustomer`
- `Orders.removeItem`
- `Orders.removeItemWith`
- `Orders.shipLines`
- `Payments.createPaymentMethod`
- `Payments.deletePaymentMethod`
- `Payments.forInvoice`
- `Payments.forOrder`
- `Payments.getByExternalId`
- `Payments.getByNumber`
- `Payments.getPaymentMethods`
- `Payments.markProcessing`
- `Payments.openCapturesForOrder`
- `Payments.setDefaultPaymentMethod`
- `Payments.update`
- `Products.listActive`
- `PurchaseOrders.acknowledge`
- `PurchaseOrders.addItem`
- `PurchaseOrders.complete`
- `PurchaseOrders.countSuppliers`
- `PurchaseOrders.deleteSupplier`
- `PurchaseOrders.forSupplier`
- `PurchaseOrders.getByNumber`
- `PurchaseOrders.getSupplierByCode`
- `PurchaseOrders.hold`
- `PurchaseOrders.removeItem`
- `PurchaseOrders.update`
- `PurchaseOrders.updateItem`
- `PurchaseOrders.updateSupplier`
- `Quality.cancelNcr`
- `Quality.countInspections`
- `Quality.countNcrs`
- `Quality.createDefectCode`
- `Quality.deactivateDefectCode`
- `Quality.deleteInspection`
- `Quality.getActiveHoldsForLot`
- `Quality.getActiveHoldsForSku`
- `Quality.getDefectCode`
- `Quality.getInspectionByNumber`
- `Quality.getNcrByNumber`
- `Quality.getOpenNcrs`
- `Quality.getPendingInspections`
- `Quality.listDefectCodes`
- `Quality.recordInspectionResult`
- `Quality.updateInspection`
- `Receiving.countPutAways`
- `Receiving.createReceiptsBatch`
- `Receiving.deleteReceipt`
- `Receiving.getPendingPutAways`
- `Receiving.getReceiptsBatch`
- `Receiving.updateReceipt`
- `Returns.setItemDisposition`
- `Returns.update`
- `Serials.activate`
- `Serials.canShip`
- `Serials.changeStatus`
- `Serials.confirmReservation`
- `Serials.createBatch`
- `Serials.createBulk`
- `Serials.delete`
- `Serials.getBatch`
- `Serials.getBatchBySerial`
- `Serials.getForCustomer`
- `Serials.getForLot`
- `Serials.getHistory`
- `Serials.getReservation`
- `Serials.lookup`
- `Serials.markReturned`
- `Serials.markShipped`
- `Serials.moveSerial`
- `Serials.quarantineForLot`
- `Serials.releaseExpiredReservations`
- `Serials.releaseQuarantine`
- `Serials.releaseQuarantineForLot`
- `Serials.releaseReservation`
- `Serials.reserve`
- `Serials.scrap`
- `Serials.transferOwnership`
- `Serials.update`
- `Serials.validate`
- `Shipments.addEvent`
- `Shipments.forOrder`
- `Shipments.getByNumber`
- `Shipments.getByTracking`
- `Shipments.getEvents`
- `Shipments.getItems`
- `Shipments.hold`
- `Shipments.markDelivered`
- `Shipments.markFailed`
- `Shipments.markInTransit`
- `Shipments.markOutForDelivery`
- `Shipments.markProcessing`
- `Shipments.markReady`
- `Subscriptions.claimDueForBilling`
- `Subscriptions.createBillingCycle`
- `Subscriptions.createClaimedBillingCycle`
- `Subscriptions.getActiveCustomerSubscriptions`
- `Subscriptions.getActivePlans`
- `Subscriptions.getCustomerSubscriptions`
- `Subscriptions.getDueForBilling`
- `Subscriptions.getTrialsEnding`
- `Subscriptions.isActive`
- `Subscriptions.isInTrial`
- `Subscriptions.markCycleFailed`
- `Subscriptions.releaseBillingClaim`
- `Subscriptions.skipNextCycle`
- `Subscriptions.updateBillingCycleStatus`
- `Tax.customerIsExemptOn`
- `Tax.getRatesForAddress`
- `Tax.verifyExemption`
- `Warehouse.adjustBinLevel`
- `Warehouse.adjustInventory`
- `Warehouse.countBins`
- `Warehouse.countLocations`
- `Warehouse.countMovements`
- `Warehouse.createBin`
- `Warehouse.createLocationsBatch`
- `Warehouse.createZone`
- `Warehouse.deleteBin`
- `Warehouse.deleteLocation`
- `Warehouse.deleteWarehouse`
- `Warehouse.deleteZone`
- `Warehouse.getBin`
- `Warehouse.getBinByCode`
- `Warehouse.getBinLevels`
- `Warehouse.getBinLevelsForSku`
- `Warehouse.getInventoryForSku`
- `Warehouse.getLocationByCode`
- `Warehouse.getLocationInventory`
- `Warehouse.getLocationsBatch`
- `Warehouse.getLocationsForWarehouse`
- `Warehouse.getMovements`
- `Warehouse.getReceivableLocations`
- `Warehouse.getTotalOnHand`
- `Warehouse.getZone`
- `Warehouse.getZones`
- `Warehouse.listBins`
- `Warehouse.listLocationInventory`
- `Warehouse.moveBetweenBins`
- `Warehouse.moveInventory`
- `Warehouse.reconcileBins`
- `Warehouse.updateBin`
- `Warehouse.updateLocation`
- `Warehouse.updateWarehouse`
- `Warehouse.updateZone`
- `Warranties.cancelClaim`
- `Warranties.countClaims`
- `Warranties.expire`
- `Warranties.forCustomer`
- `Warranties.forOrder`
- `Warranties.getByNumber`
- `Warranties.getBySerial`
- `Warranties.getClaim`
- `Warranties.getClaimByNumber`
- `Warranties.getClaims`
- `Warranties.isValid`
- `Warranties.listClaims`
- `Warranties.transfer`
- `Warranties.update`
- `Warranties.updateClaim`
- `Warranties.void`
- `WorkOrders.addMaterial`
- `WorkOrders.addTask`
- `WorkOrders.completeTask`
- `WorkOrders.consumeMaterial`
- `WorkOrders.delete`
- `WorkOrders.forBom`
- `WorkOrders.forProduct`
- `WorkOrders.getByNumber`
- `WorkOrders.getMaterials`
- `WorkOrders.getTasks`
- `WorkOrders.hold`
- `WorkOrders.removeTask`
- `WorkOrders.resume`
- `WorkOrders.startTask`
- `WorkOrders.updateTask`
- `X402.acknowledgeAgentMessage`
- `X402.activeAgents`
- `X402.activeIntentForCart`
- `X402.adjustCreditBalance`
- `X402.agentsByTrustLevel`
- `X402.cancelIntent`
- `X402.chargeCreditTerms`
- `X402.confirmDelivery`
- `X402.countAgents`
- `X402.countIntents`
- `X402.countPurchases`
- `X402.countQuotes`
- `X402.createCartPayment`
- `X402.createCreditTerms`
- `X402.createPurchase`
- `X402.createQuote`
- `X402.deleteAgent`
- `X402.expireStaleIntents`
- `X402.failAgentMessage`
- `X402.getAgentMessage`
- `X402.getCreditTerms`
- `X402.getOrCreateCreditAccount`
- `X402.getPurchase`
- `X402.getPurchaseByNumber`
- `X402.getQuote`
- `X402.getQuoteByNumber`
- `X402.hasValidSignature`
- `X402.intentsByStatus`
- `X402.intentsForCart`
- `X402.intentsForOrder`
- `X402.isReadyForSettlement`
- `X402.linkPurchaseToOrder`
- `X402.listAgentMessages`
- `X402.listCreditTerms`
- `X402.listCreditTermsEntries`
- `X402.listPurchases`
- `X402.listQuotes`
- `X402.markBatched`
- `X402.markExpired`
- `X402.markFailed`
- `X402.markSequenced`
- `X402.pendingIntents`
- `X402.reactivateAgent`
- `X402.recordCreditTermsPayment`
- `X402.sendAgentMessage`
- `X402.settledIntents`
- `X402.signedIntents`
- `X402.suspendAgent`
- `X402.updateAgent`
- `X402.updatePurchaseStatus`
- `X402.updateQuoteStatus`
- `X402.verifiedAgents`

## Stale Audited Method Mappings

None.

## Invalid Audited Tool References

None.

