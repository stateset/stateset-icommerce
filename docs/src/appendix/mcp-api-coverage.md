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
| Domain tools | 994 |
| Commerce getters | 68 |
| Mapped getters | 68 |
| Audited classes | 32 |
| Audited methods | 837 |
| Mapped audited methods | 590 |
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
| `AccountsPayable` | 37 | 26 | 11 | 0 | 0 |
| `AccountsReceivable` | 27 | 20 | 7 | 0 | 0 |
| `Analytics` | 14 | 14 | 0 | 0 | 0 |
| `Backorders` | 21 | 21 | 0 | 0 | 0 |
| `Bom` | 13 | 9 | 4 | 0 | 0 |
| `Carts` | 33 | 33 | 0 | 0 | 0 |
| `CostAccounting` | 29 | 8 | 21 | 0 | 0 |
| `Credit` | 29 | 10 | 19 | 0 | 0 |
| `CurrencyOperations` | 17 | 17 | 0 | 0 | 0 |
| `Customers` | 13 | 13 | 0 | 0 | 0 |
| `CustomObjects` | 12 | 12 | 0 | 0 | 0 |
| `Fulfillment` | 44 | 19 | 25 | 0 | 0 |
| `GeneralLedger` | 37 | 33 | 4 | 0 | 0 |
| `Inventory` | 16 | 11 | 5 | 0 | 0 |
| `Invoices` | 22 | 14 | 8 | 0 | 0 |
| `Lots` | 31 | 12 | 19 | 0 | 0 |
| `Orders` | 18 | 15 | 3 | 0 | 0 |
| `Payments` | 27 | 21 | 6 | 0 | 0 |
| `Products` | 17 | 17 | 0 | 0 | 0 |
| `Promotions` | 20 | 20 | 0 | 0 | 0 |
| `PurchaseOrders` | 26 | 17 | 9 | 0 | 0 |
| `Quality` | 33 | 25 | 8 | 0 | 0 |
| `Receiving` | 22 | 20 | 2 | 0 | 0 |
| `Returns` | 15 | 13 | 2 | 0 | 0 |
| `Serials` | 31 | 13 | 18 | 0 | 0 |
| `Shipments` | 23 | 20 | 3 | 0 | 0 |
| `Subscriptions` | 33 | 30 | 3 | 0 | 0 |
| `Tax` | 21 | 21 | 0 | 0 | 0 |
| `Warehouse` | 43 | 14 | 29 | 0 | 0 |
| `Warranties` | 24 | 13 | 11 | 0 | 0 |
| `WorkOrders` | 24 | 12 | 12 | 0 | 0 |
| `X402` | 65 | 47 | 18 | 0 | 0 |

## Uncovered Commerce Getters

None.

## Stale Getter Mappings

None.

## Uncovered Audited Methods

- `AccountsPayable.addBillItem`
- `AccountsPayable.clearPayment`
- `AccountsPayable.countPayments`
- `AccountsPayable.deleteBill`
- `AccountsPayable.getPaymentAllocations`
- `AccountsPayable.getPaymentRunBills`
- `AccountsPayable.getPaymentsForBill`
- `AccountsPayable.getSupplierSummary`
- `AccountsPayable.listPayments`
- `AccountsPayable.removeBillItem`
- `AccountsPayable.updateBill`
- `AccountsReceivable.generateStatement`
- `AccountsReceivable.getCustomerSummary`
- `AccountsReceivable.getInvoicesDueForDunning`
- `AccountsReceivable.listCollectionActivities`
- `AccountsReceivable.logCollectionActivity`
- `AccountsReceivable.sendDunningLetter`
- `AccountsReceivable.updateCollectionStatus`
- `Bom.delete`
- `Bom.removeComponent`
- `Bom.update`
- `Bom.updateComponent`
- `CostAccounting.applyAdjustment`
- `CostAccounting.approveAdjustment`
- `CostAccounting.calculateRollup`
- `CostAccounting.closeBooksCheck`
- `CostAccounting.createAdjustment`
- `CostAccounting.createCostLayer`
- `CostAccounting.getAdjustment`
- `CostAccounting.getCostLayer`
- `CostAccounting.getLayersRemaining`
- `CostAccounting.getRollup`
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
- `Credit.applyPayment`
- `Credit.chargeCredit`
- `Credit.getActiveHolds`
- `Credit.getAgingReport`
- `Credit.getApplication`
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
- `Fulfillment.countShips`
- `Fulfillment.createPack`
- `Fulfillment.createPick`
- `Fulfillment.createPicksForOrder`
- `Fulfillment.createShip`
- `Fulfillment.getCartonItems`
- `Fulfillment.getCartons`
- `Fulfillment.getPack`
- `Fulfillment.getShip`
- `Fulfillment.listPacks`
- `Fulfillment.listShips`
- `Fulfillment.markLabelPrinted`
- `Fulfillment.printLabel`
- `Fulfillment.reportShort`
- `Fulfillment.startPack`
- `GeneralLedger.deleteAccount`
- `GeneralLedger.getAccountHierarchy`
- `GeneralLedger.getAccountTransactions`
- `GeneralLedger.updateAccount`
- `Inventory.getReorderNeeded`
- `Inventory.getReservation`
- `Inventory.getTransactions`
- `Inventory.list`
- `Inventory.listReservationsByReference`
- `Invoices.addItem`
- `Invoices.dispute`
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
- `Lots.delete`
- `Lots.deleteCertificate`
- `Lots.getCertificates`
- `Lots.getChildren`
- `Lots.getLocations`
- `Lots.getParents`
- `Lots.getQuantityAtLocation`
- `Lots.getTransactions`
- `Lots.merge`
- `Lots.releaseReservation`
- `Lots.reserve`
- `Lots.split`
- `Lots.trace`
- `Lots.transfer`
- `Lots.update`
- `Orders.addItem`
- `Orders.removeItem`
- `Orders.removeItemWith`
- `Payments.createPaymentMethod`
- `Payments.deletePaymentMethod`
- `Payments.getPaymentMethods`
- `Payments.markProcessing`
- `Payments.setDefaultPaymentMethod`
- `Payments.update`
- `PurchaseOrders.acknowledge`
- `PurchaseOrders.addItem`
- `PurchaseOrders.complete`
- `PurchaseOrders.deleteSupplier`
- `PurchaseOrders.hold`
- `PurchaseOrders.removeItem`
- `PurchaseOrders.update`
- `PurchaseOrders.updateItem`
- `PurchaseOrders.updateSupplier`
- `Quality.cancelNcr`
- `Quality.createDefectCode`
- `Quality.deactivateDefectCode`
- `Quality.deleteInspection`
- `Quality.getDefectCode`
- `Quality.listDefectCodes`
- `Quality.recordInspectionResult`
- `Quality.updateInspection`
- `Receiving.deleteReceipt`
- `Receiving.updateReceipt`
- `Returns.setItemDisposition`
- `Returns.update`
- `Serials.activate`
- `Serials.changeStatus`
- `Serials.confirmReservation`
- `Serials.delete`
- `Serials.getHistory`
- `Serials.getReservation`
- `Serials.markReturned`
- `Serials.markShipped`
- `Serials.moveSerial`
- `Serials.quarantineForLot`
- `Serials.releaseQuarantine`
- `Serials.releaseQuarantineForLot`
- `Serials.releaseReservation`
- `Serials.reserve`
- `Serials.scrap`
- `Serials.transferOwnership`
- `Serials.update`
- `Serials.validate`
- `Shipments.addEvent`
- `Shipments.getEvents`
- `Shipments.getItems`
- `Subscriptions.createBillingCycle`
- `Subscriptions.markCycleFailed`
- `Subscriptions.updateBillingCycleStatus`
- `Warehouse.adjustBinLevel`
- `Warehouse.adjustInventory`
- `Warehouse.countBins`
- `Warehouse.countMovements`
- `Warehouse.createBin`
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
- `Warehouse.getLocationInventory`
- `Warehouse.getMovements`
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
- `Warranties.getClaim`
- `Warranties.getClaimByNumber`
- `Warranties.getClaims`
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
- `WorkOrders.getMaterials`
- `WorkOrders.getTasks`
- `WorkOrders.hold`
- `WorkOrders.removeTask`
- `WorkOrders.resume`
- `WorkOrders.startTask`
- `WorkOrders.updateTask`
- `X402.acknowledgeAgentMessage`
- `X402.cancelIntent`
- `X402.chargeCreditTerms`
- `X402.confirmDelivery`
- `X402.createCreditTerms`
- `X402.deleteAgent`
- `X402.failAgentMessage`
- `X402.getAgentMessage`
- `X402.getCreditTerms`
- `X402.linkPurchaseToOrder`
- `X402.listCreditTerms`
- `X402.listCreditTermsEntries`
- `X402.markFailed`
- `X402.reactivateAgent`
- `X402.recordCreditTermsPayment`
- `X402.suspendAgent`
- `X402.updateAgent`
- `X402.updatePurchaseStatus`

## Stale Audited Method Mappings

None.

## Invalid Audited Tool References

None.

