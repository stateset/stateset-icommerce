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
| Domain tools | 1073 |
| Commerce getters | 70 |
| Mapped getters | 68 |
| Audited classes | 32 |
| Audited methods | 809 |
| Mapped audited methods | 668 |
| Fully covered | no |

## Commerce Getter Coverage

| Getter | Mapped module | Tools |
| --- | --- | --- |
| `accountsPayable` | `accounts-payable` | 27 |
| `accountsReceivable` | `accounts-receivable` | 19 |
| `activityLogs` | `activity-logs` | 5 |
| `analytics` | `analytics` | 14 |
| `approvals` | missing | 0 |
| `backorder` | `backorders` | 20 |
| `backorders` | `backorders` | 20 |
| `bom` | `manufacturing` | 14 |
| `carts` | `carts` | 30 |
| `channels` | `channels` | 8 |
| `companies` | `companies` | 9 |
| `costAccounting` | `cost-accounting` | 14 |
| `credit` | `credit` | 15 |
| `currency` | `currency` | 13 |
| `customObjects` | `custom-objects` | 12 |
| `customers` | `customers` | 11 |
| `cycleCounts` | `cycle-counts` | 7 |
| `ediDocuments` | `edi-documents` | 5 |
| `erc8004` | `erc8004` | 5 |
| `fixedAssets` | `fixed-assets` | 9 |
| `fraud` | `fraud` | 6 |
| `fulfillment` | `fulfillment` | 20 |
| `generalLedger` | `general-ledger` | 28 |
| `giftCards` | `gift-cards` | 7 |
| `inboundShipments` | `inbound-shipments` | 8 |
| `integrationFieldMappings` | `integration-field-mappings` | 8 |
| `integrationMappings` | `integration-mappings` | 7 |
| `inventory` | `inventory` | 12 |
| `invoices` | `invoices` | 7 |
| `lots` | `lots` | 17 |
| `loyalty` | `loyalty` | 8 |
| `maintenance` | `maintenance` | 5 |
| `orders` | `orders` | 6 |
| `outbox` | missing | 0 |
| `paymentObligations` | `payment-obligations` | 7 |
| `payments` | `payments` | 21 |
| `prepayments` | `prepayments` | 8 |
| `priceLevels` | `price-levels` | 9 |
| `priceSchedules` | `price-schedules` | 10 |
| `printStations` | `print-stations` | 8 |
| `productionBatches` | `production-batches` | 8 |
| `products` | `products` | 14 |
| `promotions` | `promotions` | 17 |
| `purchaseOrders` | `suppliers` | 12 |
| `purgatory` | `purgatory` | 6 |
| `quality` | `quality` | 17 |
| `receiving` | `receiving` | 16 |
| `returns` | `returns` | 12 |
| `revenueRecognition` | `revenue-recognition` | 6 |
| `reviews` | `reviews` | 7 |
| `searchConfig` | `search-config` | 7 |
| `segments` | `segments` | 5 |
| `serials` | `serials` | 10 |
| `shipments` | `shipments` | 20 |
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
| `warehouse` | `warehouse` | 20 |
| `warranties` | `warranties` | 10 |
| `wishlists` | `wishlists` | 6 |
| `workOrders` | `manufacturing` | 14 |
| `x402` | `x402` | 14 |

## Audited Class Coverage

| Class | Methods | Mapped | Uncovered | Stale mappings | Invalid tool refs |
| --- | --- | --- | --- | --- | --- |
| `AccountsPayable` | 36 | 32 | 4 | 0 | 0 |
| `AccountsReceivable` | 27 | 24 | 3 | 0 | 0 |
| `Analytics` | 14 | 14 | 0 | 0 | 0 |
| `Backorders` | 21 | 21 | 0 | 0 | 0 |
| `Bom` | 12 | 9 | 3 | 0 | 0 |
| `Carts` | 33 | 33 | 0 | 0 | 0 |
| `CostAccounting` | 25 | 18 | 7 | 0 | 0 |
| `Credit` | 29 | 18 | 11 | 0 | 0 |
| `CurrencyOperations` | 17 | 17 | 0 | 0 | 0 |
| `Customers` | 13 | 13 | 0 | 0 | 0 |
| `CustomObjects` | 12 | 12 | 0 | 0 | 0 |
| `Fulfillment` | 44 | 27 | 17 | 0 | 0 |
| `GeneralLedger` | 36 | 35 | 1 | 0 | 0 |
| `Inventory` | 16 | 16 | 0 | 0 | 0 |
| `Invoices` | 22 | 14 | 8 | 0 | 0 |
| `Lots` | 29 | 19 | 10 | 0 | 0 |
| `Orders` | 18 | 15 | 3 | 0 | 0 |
| `Payments` | 24 | 22 | 2 | 0 | 0 |
| `Products` | 17 | 17 | 0 | 0 | 0 |
| `Promotions` | 20 | 20 | 0 | 0 | 0 |
| `PurchaseOrders` | 25 | 17 | 8 | 0 | 0 |
| `Quality` | 32 | 27 | 5 | 0 | 0 |
| `Receiving` | 21 | 20 | 1 | 0 | 0 |
| `Returns` | 15 | 13 | 2 | 0 | 0 |
| `Serials` | 30 | 15 | 15 | 0 | 0 |
| `Shipments` | 23 | 22 | 1 | 0 | 0 |
| `Subscriptions` | 30 | 30 | 0 | 0 | 0 |
| `Tax` | 22 | 21 | 1 | 0 | 0 |
| `Warehouse` | 39 | 28 | 11 | 0 | 0 |
| `Warranties` | 24 | 18 | 6 | 0 | 0 |
| `WorkOrders` | 23 | 14 | 9 | 0 | 0 |
| `X402` | 60 | 47 | 13 | 0 | 0 |

## Uncovered Commerce Getters

- `approvals`
- `outbox`

## Stale Getter Mappings

None.

## Uncovered Audited Methods

- `AccountsPayable.addBillItem`
- `AccountsPayable.clearPayment`
- `AccountsPayable.removeBillItem`
- `AccountsPayable.updateBill`
- `AccountsReceivable.logCollectionActivity`
- `AccountsReceivable.sendDunningLetter`
- `AccountsReceivable.updateCollectionStatus`
- `Bom.removeComponent`
- `Bom.update`
- `Bom.updateComponent`
- `CostAccounting.applyAdjustment`
- `CostAccounting.approveAdjustment`
- `CostAccounting.calculateRollup`
- `CostAccounting.createAdjustment`
- `CostAccounting.createCostLayer`
- `CostAccounting.recordVariance`
- `CostAccounting.rejectAdjustment`
- `Credit.applyPayment`
- `Credit.chargeCredit`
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
- `Fulfillment.createPack`
- `Fulfillment.createPick`
- `Fulfillment.createPicksForOrder`
- `Fulfillment.createShip`
- `Fulfillment.markLabelPrinted`
- `Fulfillment.printLabel`
- `Fulfillment.reportShort`
- `Fulfillment.startPack`
- `GeneralLedger.updateAccount`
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
- `Lots.merge`
- `Lots.releaseReservation`
- `Lots.reserve`
- `Lots.split`
- `Lots.transfer`
- `Lots.update`
- `Orders.addItem`
- `Orders.removeItem`
- `Orders.removeItemWith`
- `Payments.markProcessing`
- `Payments.update`
- `PurchaseOrders.acknowledge`
- `PurchaseOrders.addItem`
- `PurchaseOrders.complete`
- `PurchaseOrders.hold`
- `PurchaseOrders.removeItem`
- `PurchaseOrders.update`
- `PurchaseOrders.updateItem`
- `PurchaseOrders.updateSupplier`
- `Quality.cancelNcr`
- `Quality.createDefectCode`
- `Quality.deactivateDefectCode`
- `Quality.recordInspectionResult`
- `Quality.updateInspection`
- `Receiving.updateReceipt`
- `Returns.setItemDisposition`
- `Returns.update`
- `Serials.activate`
- `Serials.changeStatus`
- `Serials.confirmReservation`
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
- `Tax.calculateForItemExact`
- `Warehouse.adjustBinLevel`
- `Warehouse.adjustInventory`
- `Warehouse.createBin`
- `Warehouse.createZone`
- `Warehouse.moveBetweenBins`
- `Warehouse.moveInventory`
- `Warehouse.reconcileBins`
- `Warehouse.updateBin`
- `Warehouse.updateLocation`
- `Warehouse.updateWarehouse`
- `Warehouse.updateZone`
- `Warranties.cancelClaim`
- `Warranties.expire`
- `Warranties.transfer`
- `Warranties.update`
- `Warranties.updateClaim`
- `Warranties.void`
- `WorkOrders.addMaterial`
- `WorkOrders.addTask`
- `WorkOrders.completeTask`
- `WorkOrders.consumeMaterial`
- `WorkOrders.hold`
- `WorkOrders.removeTask`
- `WorkOrders.resume`
- `WorkOrders.startTask`
- `WorkOrders.updateTask`
- `X402.cancelIntent`
- `X402.chargeCreditTerms`
- `X402.confirmDelivery`
- `X402.createCreditTerms`
- `X402.getAgentMessage`
- `X402.getCreditTerms`
- `X402.listCreditTerms`
- `X402.listCreditTermsEntries`
- `X402.reactivateAgent`
- `X402.recordCreditTermsPayment`
- `X402.suspendAgent`
- `X402.updateAgent`
- `X402.updatePurchaseStatus`

## Stale Audited Method Mappings

None.

## Invalid Audited Tool References

None.

