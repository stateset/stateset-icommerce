package stateset

import (
	"testing"
)

func strPtrSC(s string) *string { return &s }
func boolPtrSC(b bool) *bool    { return &b }
func int32PtrSC(v int32) *int32 { return &v }

func TestSupplyChainPurchaseOrdersAndSuppliersParity(t *testing.T) {
	commerce, err := New(":memory:")
	if err != nil {
		t.Fatalf("failed to create commerce: %v", err)
	}
	defer commerce.Close()

	// Create warehouse & receiving location for PO receipt
	wh, err := commerce.Warehouse().CreateWarehouse(CreateWarehouseInput{
		Code:          "WH-PO-1",
		Name:          "PO Distribution Center",
		WarehouseType: "distribution",
	})
	if err != nil {
		t.Fatalf("create warehouse: %v", err)
	}
	loc, err := commerce.Warehouse().CreateLocation(CreateLocationInput{
		WarehouseID:  wh.ID,
		Code:         strPtrSC("RCV-01"),
		LocationType: "receiving",
		IsReceivable: boolPtrSC(true),
		IsPickable:   boolPtrSC(false),
	})
	if err != nil {
		t.Fatalf("create receiving location: %v", err)
	}

	// Supplier lifecycle
	sup, err := commerce.Suppliers().Create("Northwind Supply", "orders@northwind.example", "+1-555-0100")
	if err != nil {
		t.Fatalf("create supplier: %v", err)
	}
	if sup.SupplierCode == nil || *sup.SupplierCode == "" {
		t.Fatalf("expected auto-generated supplier code")
	}
	byCode, err := commerce.Suppliers().GetByCode(*sup.SupplierCode)
	if err != nil || byCode == nil || byCode.ID != sup.ID {
		t.Fatalf("GetByCode mismatch: %v, %+v", err, byCode)
	}
	updatedSup, err := commerce.Suppliers().Update(sup.ID, UpdateSupplierInput{
		Notes: strPtrSC("Preferred vendor"),
	})
	if err != nil || updatedSup.Notes == nil || *updatedSup.Notes != "Preferred vendor" {
		t.Fatalf("Update supplier failed: %v, %+v", err, updatedSup)
	}
	supCount, err := commerce.Suppliers().Count(&SupplierFilter{ActiveOnly: boolPtrSC(true)})
	if err != nil || supCount < 1 {
		t.Fatalf("Count suppliers failed: count=%d err=%v", supCount, err)
	}

	// Create inventory item for PO SKU so stock ledger accepts PO receiving
	if _, err := commerce.Inventory().CreateItem("PO-SKU-1", "Bolt Pack", 0); err != nil {
		t.Fatalf("create inventory item: %v", err)
	}

	// Purchase order full lifecycle + line items
	po, err := commerce.PurchaseOrders().Create(sup.ID, []PurchaseOrderItem{
		{SKU: "PO-SKU-1", Name: "Bolt Pack", Quantity: "10", UnitCost: "4.50"},
	})
	if err != nil {
		t.Fatalf("create PO: %v", err)
	}
	byNum, err := commerce.PurchaseOrders().GetByNumber(po.PONumber)
	if err != nil || byNum == nil || byNum.ID != po.ID {
		t.Fatalf("GetByNumber failed: %v, %+v", err, byNum)
	}
	po, err = commerce.PurchaseOrders().Update(po.ID, UpdatePurchaseOrderInput{
		Notes: strPtrSC("Priority replenishment"),
	})
	if err != nil {
		t.Fatalf("Update PO: %v", err)
	}
	addedItem, err := commerce.PurchaseOrders().AddItem(po.ID, CreatePurchaseOrderItemInput{
		SKU:      "PO-SKU-2",
		Name:     "Washer Pack",
		Quantity: "5",
		UnitCost: "1.25",
	})
	if err != nil {
		t.Fatalf("AddItem: %v", err)
	}
	updatedItem, err := commerce.PurchaseOrders().UpdateItem(addedItem.ID, CreatePurchaseOrderItemInput{
		SKU:      "PO-SKU-2",
		Name:     "Washer Pack XL",
		Quantity: "8",
		UnitCost: "1.50",
	})
	if err != nil || updatedItem.Name != "Washer Pack XL" {
		t.Fatalf("UpdateItem failed: %v, %+v", err, updatedItem)
	}
	if err := commerce.PurchaseOrders().RemoveItem(addedItem.ID); err != nil {
		t.Fatalf("RemoveItem: %v", err)
	}
	items, err := commerce.PurchaseOrders().GetItems(po.ID)
	if err != nil || len(items) != 1 {
		t.Fatalf("GetItems expected 1 item, got %d (err=%v)", len(items), err)
	}
	forSup, err := commerce.PurchaseOrders().ForSupplier(sup.ID)
	if err != nil || len(forSup) != 1 {
		t.Fatalf("ForSupplier expected 1 PO, got %d (err=%v)", len(forSup), err)
	}
	poCount, err := commerce.PurchaseOrders().Count(&PurchaseOrderFilter{SupplierID: strPtrSC(sup.ID)})
	if err != nil || poCount != 1 {
		t.Fatalf("Count POs expected 1, got %d (err=%v)", poCount, err)
	}

	if _, err := commerce.PurchaseOrders().Submit(po.ID); err != nil {
		t.Fatalf("Submit PO: %v", err)
	}
	if _, err := commerce.PurchaseOrders().Approve(po.ID, "buyer_1"); err != nil {
		t.Fatalf("Approve PO: %v", err)
	}
	if _, err := commerce.PurchaseOrders().Send(po.ID); err != nil {
		t.Fatalf("Send PO: %v", err)
	}
	if _, err := commerce.PurchaseOrders().Acknowledge(po.ID, "SUP-REF-42"); err != nil {
		t.Fatalf("Acknowledge PO: %v", err)
	}
	if _, err := commerce.PurchaseOrders().Hold(po.ID); err != nil {
		t.Fatalf("Hold PO: %v", err)
	}
	// Receive against a second sent PO and complete it
	po2, err := commerce.PurchaseOrders().Create(sup.ID, []PurchaseOrderItem{
		{SKU: "PO-SKU-1", Name: "Bolt Pack", Quantity: "6", UnitCost: "4.50"},
	})
	if err != nil {
		t.Fatalf("create PO2: %v", err)
	}
	po2Items, err := commerce.PurchaseOrders().GetItems(po2.ID)
	if err != nil || len(po2Items) != 1 {
		t.Fatalf("GetItems PO2: %v", err)
	}
	if _, err := commerce.PurchaseOrders().Submit(po2.ID); err != nil {
		t.Fatalf("Submit PO2: %v", err)
	}
	if _, err := commerce.PurchaseOrders().Approve(po2.ID, "buyer_1"); err != nil {
		t.Fatalf("Approve PO2: %v", err)
	}
	if _, err := commerce.PurchaseOrders().Send(po2.ID); err != nil {
		t.Fatalf("Send PO2: %v", err)
	}
	po2, err = commerce.PurchaseOrders().Receive(po2.ID, ReceivePurchaseOrderItemsInput{
		WarehouseID:         wh.ID,
		ReceivingLocationID: loc.ID,
		Items: []ReceivePurchaseOrderItemInput{
			{ItemID: po2Items[0].ID, QuantityReceived: "6"},
		},
	})
	if err != nil {
		t.Fatalf("Receive PO2: %v", err)
	}
	if _, err := commerce.PurchaseOrders().Complete(po2.ID); err != nil {
		t.Fatalf("Complete PO2: %v", err)
	}

	// Delete a spare supplier
	supDel, err := commerce.Suppliers().Create("Disposable Vendor", "", "")
	if err != nil {
		t.Fatalf("create spare supplier: %v", err)
	}
	if err := commerce.Suppliers().Delete(supDel.ID); err != nil {
		t.Fatalf("delete supplier: %v", err)
	}
}

func TestSupplyChainWarehouseCycleCountsAndBins(t *testing.T) {
	commerce, err := New(":memory:")
	if err != nil {
		t.Fatalf("failed to create commerce: %v", err)
	}
	defer commerce.Close()

	wh, err := commerce.Warehouse().CreateWarehouse(CreateWarehouseInput{
		Code:          "WH-WMS-1",
		Name:          "Reno Hub",
		WarehouseType: "distribution",
		Timezone:      strPtrSC("America/Los_Angeles"),
	})
	if err != nil {
		t.Fatalf("CreateWarehouse: %v", err)
	}
	gotWH, err := commerce.Warehouse().GetWarehouse(wh.ID)
	if err != nil || gotWH == nil || gotWH.Code != "WH-WMS-1" {
		t.Fatalf("GetWarehouse: %v, %+v", err, gotWH)
	}
	byCodeWH, err := commerce.Warehouse().GetWarehouseByCode("WH-WMS-1")
	if err != nil || byCodeWH == nil || byCodeWH.ID != wh.ID {
		t.Fatalf("GetWarehouseByCode: %v, %+v", err, byCodeWH)
	}
	if _, err := commerce.Warehouse().UpdateWarehouse(wh.ID, UpdateWarehouseInput{Name: strPtrSC("Reno West Hub")}); err != nil {
		t.Fatalf("UpdateWarehouse: %v", err)
	}
	whList, err := commerce.Warehouse().ListWarehouses(&WarehouseFilter{IsActive: boolPtrSC(true)})
	if err != nil || len(whList) < 1 {
		t.Fatalf("ListWarehouses: %v", err)
	}
	whCount, err := commerce.Warehouse().CountWarehouses(nil)
	if err != nil || whCount < 1 {
		t.Fatalf("CountWarehouses: %v", err)
	}

	// Zones
	zone, err := commerce.Warehouse().CreateZone(CreateZoneInput{
		WarehouseID: wh.ID,
		Code:        "Z-A",
		Name:        "Pick Zone A",
	})
	if err != nil {
		t.Fatalf("CreateZone: %v", err)
	}
	if gotZone, err := commerce.Warehouse().GetZone(zone.ID); err != nil || gotZone == nil {
		t.Fatalf("GetZone: %v", err)
	}
	if zones, err := commerce.Warehouse().GetZones(wh.ID); err != nil || len(zones) != 1 {
		t.Fatalf("GetZones: %v, len=%d", err, len(zones))
	}
	if _, err := commerce.Warehouse().UpdateZone(zone.ID, UpdateZoneInput{Description: strPtrSC("Fast movers")}); err != nil {
		t.Fatalf("UpdateZone: %v", err)
	}

	// Locations + batch
	locA, err := commerce.Warehouse().CreateLocation(CreateLocationInput{
		WarehouseID:  wh.ID,
		Code:         strPtrSC("A-01-01"),
		LocationType: "pick",
		Zone:         strPtrSC("Z-A"),
		IsPickable:   boolPtrSC(true),
		IsReceivable: boolPtrSC(true),
	})
	if err != nil {
		t.Fatalf("CreateLocation A: %v", err)
	}
	locB, err := commerce.Warehouse().CreateLocation(CreateLocationInput{
		WarehouseID:  wh.ID,
		Code:         strPtrSC("A-01-02"),
		LocationType: "bulk",
		Zone:         strPtrSC("Z-A"),
		IsPickable:   boolPtrSC(true),
		IsReceivable: boolPtrSC(true),
	})
	if err != nil {
		t.Fatalf("CreateLocation B: %v", err)
	}
	if gotLoc, err := commerce.Warehouse().GetLocation(locA.ID); err != nil || gotLoc == nil {
		t.Fatalf("GetLocation: %v", err)
	}
	if gotLoc, err := commerce.Warehouse().GetLocationByCode(wh.ID, "A-01-01"); err != nil || gotLoc == nil {
		t.Fatalf("GetLocationByCode: %v", err)
	}
	if _, err := commerce.Warehouse().UpdateLocation(locB.ID, UpdateLocationInput{Bin: strPtrSC("02")}); err != nil {
		t.Fatalf("UpdateLocation: %v", err)
	}
	if _, err := commerce.Warehouse().ListLocations(&LocationFilter{WarehouseID: int32PtrSC(wh.ID)}); err != nil {
		t.Fatalf("ListLocations: %v", err)
	}
	if cnt, err := commerce.Warehouse().CountLocations(&LocationFilter{WarehouseID: int32PtrSC(wh.ID)}); err != nil || cnt < 2 {
		t.Fatalf("CountLocations: %v, cnt=%d", err, cnt)
	}
	if _, err := commerce.Warehouse().GetLocationsForWarehouse(wh.ID); err != nil {
		t.Fatalf("GetLocationsForWarehouse: %v", err)
	}
	if _, err := commerce.Warehouse().GetReceivableLocations(wh.ID); err != nil {
		t.Fatalf("GetReceivableLocations: %v", err)
	}
	batchLocs, err := commerce.Warehouse().CreateLocationsBatch([]CreateLocationInput{
		{WarehouseID: wh.ID, Code: strPtrSC("B-01-01"), LocationType: "staging"},
	})
	if err != nil || batchLocs.SuccessCount != 1 {
		t.Fatalf("CreateLocationsBatch: %v, %+v", err, batchLocs)
	}
	gotBatch, err := commerce.Warehouse().GetLocationsBatch([]int32{locA.ID, locB.ID})
	if err != nil || len(gotBatch) != 2 {
		t.Fatalf("GetLocationsBatch: %v, len=%d", err, len(gotBatch))
	}

	// Location Inventory & Movements
	if _, err := commerce.Inventory().CreateItem("WMS-SKU-1", "Valve", 0); err != nil {
		t.Fatalf("CreateItem: %v", err)
	}
	if _, err := commerce.Warehouse().AdjustInventory(AdjustLocationInventoryInput{
		LocationID: locA.ID,
		SKU:        "WMS-SKU-1",
		Quantity:   "25",
		Reason:     "Initial receipt",
	}); err != nil {
		t.Fatalf("AdjustInventory: %v", err)
	}
	if _, err := commerce.Warehouse().MoveInventory(MoveInventoryInput{
		FromLocationID: locA.ID,
		ToLocationID:   locB.ID,
		SKU:            "WMS-SKU-1",
		Quantity:       "10",
		Reason:         strPtrSC("Replenish bulk"),
	}); err != nil {
		t.Fatalf("MoveInventory: %v", err)
	}
	if inv, err := commerce.Warehouse().GetLocationInventory(locA.ID); err != nil || len(inv) == 0 {
		t.Fatalf("GetLocationInventory: %v", err)
	}
	if inv, err := commerce.Warehouse().GetInventoryForSKU(wh.ID, "WMS-SKU-1"); err != nil || len(inv) < 2 {
		t.Fatalf("GetInventoryForSKU: %v, len=%d", err, len(inv))
	}
	if _, err := commerce.Warehouse().ListLocationInventory(&LocationInventoryFilter{WarehouseID: int32PtrSC(wh.ID)}); err != nil {
		t.Fatalf("ListLocationInventory: %v", err)
	}
	if pickable, err := commerce.Warehouse().GetPickableLocations(wh.ID, "WMS-SKU-1"); err != nil || len(pickable) == 0 {
		t.Fatalf("GetPickableLocations: %v", err)
	}
	avail, err := commerce.Warehouse().GetTotalAvailable(wh.ID, "WMS-SKU-1")
	if err != nil || avail != "25" {
		t.Fatalf("GetTotalAvailable expected 25, got %q (err=%v)", avail, err)
	}
	onHand, err := commerce.Warehouse().GetTotalOnHand(wh.ID, "WMS-SKU-1")
	if err != nil || onHand != "25" {
		t.Fatalf("GetTotalOnHand expected 25, got %q (err=%v)", onHand, err)
	}
	if _, err := commerce.Warehouse().GetMovements(&MovementFilter{WarehouseID: int32PtrSC(wh.ID)}); err != nil {
		t.Fatalf("GetMovements: %v", err)
	}
	if mCount, err := commerce.Warehouse().CountMovements(&MovementFilter{WarehouseID: int32PtrSC(wh.ID)}); err != nil || mCount < 2 {
		t.Fatalf("CountMovements: %v, cnt=%d", err, mCount)
	}

	// Cycle Counts
	cc, err := commerce.Warehouse().CreateCycleCount(CreateCycleCountInput{
		WarehouseID: wh.ID,
		LocationID:  int32PtrSC(locA.ID),
		CountedBy:   strPtrSC("counter_1"),
		Lines: []CreateCycleCountLineInput{
			{SKU: "WMS-SKU-1"},
		},
	})
	if err != nil {
		t.Fatalf("CreateCycleCount: %v", err)
	}
	if gotCC, err := commerce.Warehouse().GetCycleCount(cc.ID); err != nil || gotCC == nil {
		t.Fatalf("GetCycleCount: %v", err)
	}
	if listCC, err := commerce.Warehouse().ListCycleCounts(&CycleCountFilter{WarehouseID: int32PtrSC(wh.ID)}); err != nil || len(listCC) != 1 {
		t.Fatalf("ListCycleCounts: %v", err)
	}
	if _, err := commerce.Warehouse().StartCycleCount(cc.ID); err != nil {
		t.Fatalf("StartCycleCount: %v", err)
	}
	if _, err := commerce.Warehouse().RecordCycleCounts(cc.ID, []RecordCycleCountLineInput{
		{SKU: "WMS-SKU-1", CountedQuantity: "15"},
	}); err != nil {
		t.Fatalf("RecordCycleCounts: %v", err)
	}
	ccDone, err := commerce.Warehouse().CompleteCycleCount(cc.ID)
	if err != nil || ccDone.Status != "completed" {
		t.Fatalf("CompleteCycleCount: %v, %+v", err, ccDone)
	}
	ccCancel, err := commerce.Warehouse().CreateCycleCount(CreateCycleCountInput{
		WarehouseID: wh.ID,
		Lines:       []CreateCycleCountLineInput{{SKU: "WMS-SKU-1"}},
	})
	if err != nil {
		t.Fatalf("CreateCycleCount cancel: %v", err)
	}
	if _, err := commerce.Warehouse().CancelCycleCount(ccCancel.ID); err != nil {
		t.Fatalf("CancelCycleCount: %v", err)
	}

	// Bins
	bin1, err := commerce.Warehouse().CreateBin(CreateWarehouseBinInput{
		WarehouseID: wh.ID,
		Code:        "BIN-01",
		BinType:     "pick",
		Capacity:    strPtrSC("100"),
	})
	if err != nil {
		t.Fatalf("CreateBin 1: %v", err)
	}
	bin2, err := commerce.Warehouse().CreateBin(CreateWarehouseBinInput{
		WarehouseID: wh.ID,
		Code:        "BIN-02",
		BinType:     "bulk",
	})
	if err != nil {
		t.Fatalf("CreateBin 2: %v", err)
	}
	if gotBin, err := commerce.Warehouse().GetBin(bin1.ID); err != nil || gotBin == nil {
		t.Fatalf("GetBin: %v", err)
	}
	if gotBin, err := commerce.Warehouse().GetBinByCode(wh.ID, "BIN-01"); err != nil || gotBin == nil {
		t.Fatalf("GetBinByCode: %v", err)
	}
	if _, err := commerce.Warehouse().UpdateBin(bin2.ID, UpdateWarehouseBinInput{Zone: strPtrSC("Z-A")}); err != nil {
		t.Fatalf("UpdateBin: %v", err)
	}
	if bins, err := commerce.Warehouse().ListBins(&WarehouseBinFilter{WarehouseID: int32PtrSC(wh.ID)}); err != nil || len(bins) < 2 {
		t.Fatalf("ListBins: %v, len=%d", err, len(bins))
	}
	if bCnt, err := commerce.Warehouse().CountBins(&WarehouseBinFilter{WarehouseID: int32PtrSC(wh.ID)}); err != nil || bCnt < 2 {
		t.Fatalf("CountBins: %v, cnt=%d", err, bCnt)
	}
	if _, err := commerce.Warehouse().AdjustBinLevel(AdjustBinLevelInput{
		BinID:    bin1.ID,
		SKU:      "WMS-SKU-1",
		Quantity: "12",
		Reason:   "Bin put-away",
	}); err != nil {
		t.Fatalf("AdjustBinLevel: %v", err)
	}
	if _, err := commerce.Warehouse().MoveBetweenBins(MoveBetweenBinsInput{
		FromBinID: bin1.ID,
		ToBinID:   bin2.ID,
		SKU:       "WMS-SKU-1",
		Quantity:  "4",
	}); err != nil {
		t.Fatalf("MoveBetweenBins: %v", err)
	}
	if levels, err := commerce.Warehouse().GetBinLevels(bin1.ID); err != nil || len(levels) != 1 {
		t.Fatalf("GetBinLevels: %v", err)
	}
	if levels, err := commerce.Warehouse().GetBinLevelsForSKU(wh.ID, "WMS-SKU-1"); err != nil || len(levels) < 2 {
		t.Fatalf("GetBinLevelsForSKU: %v, len=%d", err, len(levels))
	}
	if recon, err := commerce.Warehouse().ReconcileBins(wh.ID, "WMS-SKU-1"); err != nil || recon == nil {
		t.Fatalf("ReconcileBins: %v", err)
	}

	// Clean up spare empty bin, location, zone, warehouse
	spareBin, err := commerce.Warehouse().CreateBin(CreateWarehouseBinInput{WarehouseID: wh.ID, Code: "BIN-DEL", BinType: "pick"})
	if err != nil {
		t.Fatalf("CreateBin spare: %v", err)
	}
	if err := commerce.Warehouse().DeleteBin(spareBin.ID); err != nil {
		t.Fatalf("DeleteBin: %v", err)
	}
	if err := commerce.Warehouse().DeleteLocation(batchLocs.Succeeded[0].ID); err != nil {
		t.Fatalf("DeleteLocation: %v", err)
	}
	if err := commerce.Warehouse().DeleteZone(zone.ID); err != nil {
		t.Fatalf("DeleteZone: %v", err)
	}
	spareWH, err := commerce.Warehouse().CreateWarehouse(CreateWarehouseInput{Code: "WH-DEL", Name: "Temp"})
	if err != nil {
		t.Fatalf("CreateWarehouse spare: %v", err)
	}
	if err := commerce.Warehouse().DeleteWarehouse(spareWH.ID); err != nil {
		t.Fatalf("DeleteWarehouse: %v", err)
	}
}

func TestSupplyChainFulfillmentReceivingInboundAndTransfers(t *testing.T) {
	commerce, err := New(":memory:")
	if err != nil {
		t.Fatalf("failed to create commerce: %v", err)
	}
	defer commerce.Close()

	// Seed customer, product, inventory, order, warehouses & locations
	cust, err := commerce.Customers().Create("ops@example.com", "Ada", "Lovelace", "")
	if err != nil {
		t.Fatalf("create customer: %v", err)
	}
	prod, err := commerce.Products().Create("Sensor Unit", "SNS-01", 50.0, "Industrial sensor")
	if err != nil {
		t.Fatalf("create product: %v", err)
	}
	if _, err := commerce.Products().Activate(prod.ID); err != nil {
		t.Fatalf("activate product: %v", err)
	}
	if _, err := commerce.Inventory().CreateItem("SNS-01", "Sensor Unit", 100); err != nil {
		t.Fatalf("create inventory: %v", err)
	}
	wh1, err := commerce.Warehouse().CreateWarehouse(CreateWarehouseInput{Code: "WH-SRC", Name: "Source WH"})
	if err != nil {
		t.Fatalf("create wh1: %v", err)
	}
	wh2, err := commerce.Warehouse().CreateWarehouse(CreateWarehouseInput{Code: "WH-DST", Name: "Dest WH"})
	if err != nil {
		t.Fatalf("create wh2: %v", err)
	}
	locPick, err := commerce.Warehouse().CreateLocation(CreateLocationInput{
		WarehouseID:  wh1.ID,
		Code:         strPtrSC("PICK-01"),
		LocationType: "pick",
		IsPickable:   boolPtrSC(true),
		IsReceivable: boolPtrSC(true),
	})
	if err != nil {
		t.Fatalf("create locPick: %v", err)
	}
	locStage, err := commerce.Warehouse().CreateLocation(CreateLocationInput{
		WarehouseID:  wh2.ID,
		Code:         strPtrSC("RECV-02"),
		LocationType: "receiving",
		IsReceivable: boolPtrSC(true),
	})
	if err != nil {
		t.Fatalf("create locStage: %v", err)
	}
	if _, err := commerce.Warehouse().AdjustInventory(AdjustLocationInventoryInput{
		LocationID: locPick.ID,
		SKU:        "SNS-01",
		Quantity:   "40",
		Reason:     "Seed pick stock",
	}); err != nil {
		t.Fatalf("seed pick stock: %v", err)
	}

	order, err := commerce.Orders().Create(cust.ID, []OrderItem{
		{ProductID: prod.ID, SKU: "SNS-01", Name: "Sensor Unit", Quantity: 2, UnitPrice: "50.00"},
	}, "USD")
	if err != nil {
		t.Fatalf("create order: %v", err)
	}

	// Fulfillment: Wave -> Pick -> Pack -> Carton -> Ship
	wave, err := commerce.Fulfillment().CreateWave(CreateWaveInput{
		WarehouseID: wh1.ID,
		OrderIDs:    []string{order.ID},
		Priority:    int32PtrSC(1),
	})
	if err != nil {
		t.Fatalf("CreateWave: %v", err)
	}
	if gotWave, err := commerce.Fulfillment().GetWave(wave.ID); err != nil || gotWave == nil {
		t.Fatalf("GetWave: %v", err)
	}
	if gotWave, err := commerce.Fulfillment().GetWaveByNumber(wave.WaveNumber); err != nil || gotWave == nil {
		t.Fatalf("GetWaveByNumber: %v", err)
	}
	if _, err := commerce.Fulfillment().ListWaves(&WaveFilter{WarehouseID: int32PtrSC(wh1.ID)}); err != nil {
		t.Fatalf("ListWaves: %v", err)
	}
	if waveOrders, err := commerce.Fulfillment().GetWaveOrders(wave.ID); err != nil || len(waveOrders) != 1 {
		t.Fatalf("GetWaveOrders: %v", err)
	}
	if wCnt, err := commerce.Fulfillment().CountWaves(nil); err != nil || wCnt < 1 {
		t.Fatalf("CountWaves: %v", err)
	}
	if _, err := commerce.Fulfillment().ReleaseWave(wave.ID); err != nil {
		t.Fatalf("ReleaseWave: %v", err)
	}

	picks, err := commerce.Fulfillment().CreatePicksForOrder(order.ID, wh1.ID)
	if err != nil || len(picks) == 0 {
		t.Fatalf("CreatePicksForOrder: %v, len=%d", err, len(picks))
	}
	pick := picks[0]
	if gotPick, err := commerce.Fulfillment().GetPick(pick.ID); err != nil || gotPick == nil {
		t.Fatalf("GetPick: %v", err)
	}
	if _, err := commerce.Fulfillment().ListPicks(&PickTaskFilter{OrderID: strPtrSC(order.ID)}); err != nil {
		t.Fatalf("ListPicks: %v", err)
	}
	if _, err := commerce.Fulfillment().GetPicksForOrder(order.ID); err != nil {
		t.Fatalf("GetPicksForOrder: %v", err)
	}
	if _, err := commerce.Fulfillment().GetPicksForWave(wave.ID); err != nil {
		t.Fatalf("GetPicksForWave: %v", err)
	}
	if _, err := commerce.Fulfillment().GetPicksBatch([]string{pick.ID}); err != nil {
		t.Fatalf("GetPicksBatch: %v", err)
	}
	if _, err := commerce.Fulfillment().CountPicks(nil); err != nil {
		t.Fatalf("CountPicks: %v", err)
	}
	if _, err := commerce.Fulfillment().AssignPick(pick.ID, "picker_1"); err != nil {
		t.Fatalf("AssignPick: %v", err)
	}
	if _, err := commerce.Fulfillment().StartPick(pick.ID); err != nil {
		t.Fatalf("StartPick: %v", err)
	}
	if _, err := commerce.Fulfillment().CompletePick(CompletePickInput{
		PickID:         pick.ID,
		QuantityPicked: "2",
		CompletedBy:    strPtrSC("picker_1"),
	}); err != nil {
		t.Fatalf("CompletePick: %v", err)
	}
	if _, err := commerce.Fulfillment().CompleteWave(wave.ID); err != nil {
		t.Fatalf("CompleteWave: %v", err)
	}
	readyPack, err := commerce.Fulfillment().IsOrderReadyToPack(order.ID)
	if err != nil || !readyPack {
		t.Fatalf("IsOrderReadyToPack expected true, got %v (err=%v)", readyPack, err)
	}

	// Pack & Carton
	pack, err := commerce.Fulfillment().CreatePack(CreatePackTaskInput{OrderID: order.ID})
	if err != nil {
		t.Fatalf("CreatePack: %v", err)
	}
	if _, err := commerce.Fulfillment().GetPack(pack.ID); err != nil {
		t.Fatalf("GetPack: %v", err)
	}
	if _, err := commerce.Fulfillment().ListPacks(nil); err != nil {
		t.Fatalf("ListPacks: %v", err)
	}
	if _, err := commerce.Fulfillment().CountPacks(nil); err != nil {
		t.Fatalf("CountPacks: %v", err)
	}
	if _, err := commerce.Fulfillment().AssignPack(pack.ID, "packer_1"); err != nil {
		t.Fatalf("AssignPack: %v", err)
	}
	if _, err := commerce.Fulfillment().StartPack(pack.ID); err != nil {
		t.Fatalf("StartPack: %v", err)
	}
	carton, err := commerce.Fulfillment().AddCarton(AddCartonInput{
		PackTaskID:  pack.ID,
		PackageType: "box",
		WeightKg:    strPtrSC("1.5"),
	})
	if err != nil {
		t.Fatalf("AddCarton: %v", err)
	}
	if _, err := commerce.Fulfillment().AddCartonItem(AddCartonItemInput{
		CartonID: carton.ID,
		SKU:      "SNS-01",
		Quantity: "2",
	}); err != nil {
		t.Fatalf("AddCartonItem: %v", err)
	}
	if cartons, err := commerce.Fulfillment().GetCartons(pack.ID); err != nil || len(cartons) != 1 {
		t.Fatalf("GetCartons: %v", err)
	}
	if cItems, err := commerce.Fulfillment().GetCartonItems(carton.ID); err != nil || len(cItems) != 1 {
		t.Fatalf("GetCartonItems: %v", err)
	}
	if _, err := commerce.Fulfillment().MarkLabelPrinted(carton.ID); err != nil {
		t.Fatalf("MarkLabelPrinted: %v", err)
	}
	if _, err := commerce.Fulfillment().CompletePack(pack.ID); err != nil {
		t.Fatalf("CompletePack: %v", err)
	}
	readyShip, err := commerce.Fulfillment().IsOrderReadyToShip(order.ID)
	if err != nil || !readyShip {
		t.Fatalf("IsOrderReadyToShip expected true, got %v (err=%v)", readyShip, err)
	}

	// Ship Task
	shipment, err := commerce.Shipments().Create(order.ID, "Ada Lovelace", "123 Main St", string(CarrierUPS))
	if err != nil {
		t.Fatalf("Create shipment: %v", err)
	}
	shipTask, err := commerce.Fulfillment().CreateShip(CreateShipTaskInput{
		OrderID:    order.ID,
		ShipmentID: shipment.ID,
		PackTaskID: pack.ID,
		Carrier:    strPtrSC("UPS"),
	})
	if err != nil {
		t.Fatalf("CreateShip: %v", err)
	}
	if _, err := commerce.Fulfillment().GetShip(shipTask.ID); err != nil {
		t.Fatalf("GetShip: %v", err)
	}
	if _, err := commerce.Fulfillment().ListShips(nil); err != nil {
		t.Fatalf("ListShips: %v", err)
	}
	if _, err := commerce.Fulfillment().CountShips(nil); err != nil {
		t.Fatalf("CountShips: %v", err)
	}
	if _, err := commerce.Fulfillment().AssignShip(shipTask.ID, "shipper_1"); err != nil {
		t.Fatalf("AssignShip: %v", err)
	}
	if _, err := commerce.Fulfillment().PrintLabel(shipTask.ID, "https://labels.example/1.pdf"); err != nil {
		t.Fatalf("PrintLabel: %v", err)
	}
	if _, err := commerce.Fulfillment().CompleteShip(CompleteShipInput{
		ShipTaskID:     shipTask.ID,
		TrackingNumber: "1Z999AA101",
		ShippingCost:   strPtrSC("9.99"),
	}); err != nil {
		t.Fatalf("CompleteShip: %v", err)
	}

	// Wave batch
	if wBatch, err := commerce.Fulfillment().CreateWavesBatch([]CreateWaveInput{
		{WarehouseID: wh1.ID, OrderIDs: []string{order.ID}},
	}); err != nil || wBatch.SuccessCount != 1 {
		t.Fatalf("CreateWavesBatch: %v", err)
	}

	// Receiving & Put-Away
	rcpt, err := commerce.Receiving().CreateReceipt(CreateReceiptInput{
		ReceiptType: "purchase_order",
		WarehouseID: wh1.ID,
		Carrier:     strPtrSC("FedEx"),
		Items: []CreateReceiptItemInput{
			{SKU: "SNS-01", ExpectedQuantity: "10"},
		},
	})
	if err != nil {
		t.Fatalf("CreateReceipt: %v", err)
	}
	if gotR, err := commerce.Receiving().GetReceipt(rcpt.ID); err != nil || gotR == nil {
		t.Fatalf("GetReceipt: %v", err)
	}
	if gotR, err := commerce.Receiving().GetReceiptByNumber(rcpt.ReceiptNumber); err != nil || gotR == nil {
		t.Fatalf("GetReceiptByNumber: %v", err)
	}
	if _, err := commerce.Receiving().UpdateReceipt(rcpt.ID, UpdateReceiptInput{TrackingNumber: strPtrSC("FDX-123")}); err != nil {
		t.Fatalf("UpdateReceipt: %v", err)
	}
	if _, err := commerce.Receiving().ListReceipts(&ReceiptFilter{WarehouseID: int32PtrSC(wh1.ID)}); err != nil {
		t.Fatalf("ListReceipts: %v", err)
	}
	if rCnt, err := commerce.Receiving().CountReceipts(nil); err != nil || rCnt < 1 {
		t.Fatalf("CountReceipts: %v", err)
	}
	rItems, err := commerce.Receiving().GetReceiptItems(rcpt.ID)
	if err != nil || len(rItems) != 1 {
		t.Fatalf("GetReceiptItems: %v", err)
	}
	if _, err := commerce.Receiving().StartReceiving(rcpt.ID); err != nil {
		t.Fatalf("StartReceiving: %v", err)
	}
	if _, err := commerce.Receiving().ReceiveItems(ReceiveItemsInput{
		ReceiptID:           rcpt.ID,
		ReceivingLocationID: int32PtrSC(locPick.ID),
		Items: []ReceiveItemLineInput{
			{ReceiptItemID: rItems[0].ID, QuantityReceived: "10"},
		},
	}); err != nil {
		t.Fatalf("ReceiveItems: %v", err)
	}
	if _, err := commerce.Receiving().CompleteReceiving(rcpt.ID); err != nil {
		t.Fatalf("CompleteReceiving: %v", err)
	}
	// Put-Away
	pa, err := commerce.Receiving().CreatePutAway(CreatePutAwayInput{
		ReceiptID:      rcpt.ID,
		ReceiptItemID:  rItems[0].ID,
		SKU:            "SNS-01",
		FromLocationID: int32PtrSC(locPick.ID),
		ToLocationID:   locPick.ID,
		Quantity:       "10",
	})
	if err != nil {
		t.Fatalf("CreatePutAway: %v", err)
	}
	if _, err := commerce.Receiving().GetPutAway(pa.ID); err != nil {
		t.Fatalf("GetPutAway: %v", err)
	}
	if _, err := commerce.Receiving().ListPutAways(nil); err != nil {
		t.Fatalf("ListPutAways: %v", err)
	}
	if _, err := commerce.Receiving().GetPendingPutAways(rcpt.ID); err != nil {
		t.Fatalf("GetPendingPutAways: %v", err)
	}
	if _, err := commerce.Receiving().CountPutAways(nil); err != nil {
		t.Fatalf("CountPutAways: %v", err)
	}
	if _, err := commerce.Receiving().AssignPutAway(pa.ID, "forklift_1"); err != nil {
		t.Fatalf("AssignPutAway: %v", err)
	}
	if _, err := commerce.Receiving().StartPutAway(pa.ID); err != nil {
		t.Fatalf("StartPutAway: %v", err)
	}
	if _, err := commerce.Receiving().CompletePutAway(CompletePutAwayInput{
		PutAwayID:   pa.ID,
		CompletedBy: strPtrSC("forklift_1"),
	}); err != nil {
		t.Fatalf("CompletePutAway: %v", err)
	}
	if rBatch, err := commerce.Receiving().CreateReceiptsBatch([]CreateReceiptInput{
		{ReceiptType: "adjustment", WarehouseID: wh1.ID, Items: []CreateReceiptItemInput{{SKU: "SNS-01", ExpectedQuantity: "2"}}},
	}); err != nil || rBatch.SuccessCount != 1 {
		t.Fatalf("CreateReceiptsBatch: %v", err)
	} else {
		spareRcptID := rBatch.Succeeded[0].ID
		if gotB, err := commerce.Receiving().GetReceiptsBatch([]string{rcpt.ID, spareRcptID}); err != nil || len(gotB) != 2 {
			t.Fatalf("GetReceiptsBatch: %v", err)
		}
		if err := commerce.Receiving().DeleteReceipt(spareRcptID); err != nil {
			t.Fatalf("DeleteReceipt: %v", err)
		}
	}

	// Inbound Shipments
	inSup, err := commerce.InboundShipments().IsSupported()
	if err != nil || !inSup {
		t.Fatalf("InboundShipments.IsSupported expected true, got %v (err=%v)", inSup, err)
	}
	sup, err := commerce.Suppliers().Create("ASN Vendor", "", "")
	if err != nil {
		t.Fatalf("create supplier for ASN: %v", err)
	}
	asn, err := commerce.InboundShipments().Create(CreateInboundShipmentInput{
		SupplierID: sup.ID,
		Carrier:    strPtrSC("DHL"),
		Items: []CreateInboundShipmentItemInput{
			{ProductID: prod.ID, SKU: "SNS-01", QuantityExpected: "15"},
		},
	})
	if err != nil {
		t.Fatalf("InboundShipments.Create: %v", err)
	}
	if gotASN, err := commerce.InboundShipments().Get(asn.ID); err != nil || gotASN == nil {
		t.Fatalf("InboundShipments.Get: %v", err)
	}
	if listASN, err := commerce.InboundShipments().List(nil); err != nil || len(listASN) != 1 {
		t.Fatalf("InboundShipments.List: %v", err)
	}
	if _, err := commerce.InboundShipments().MarkInTransit(asn.ID); err != nil {
		t.Fatalf("MarkInTransit: %v", err)
	}
	if _, err := commerce.InboundShipments().MarkArrived(asn.ID); err != nil {
		t.Fatalf("MarkArrived: %v", err)
	}
	asn, err = commerce.InboundShipments().ReceiveLine(asn.ID, asn.Items[0].ID, "15")
	if err != nil || asn.Status != "received" {
		t.Fatalf("ReceiveLine inbound: %v, status=%s", err, asn.Status)
	}
	asnCancel, err := commerce.InboundShipments().Create(CreateInboundShipmentInput{
		SupplierID: sup.ID,
		Items:      []CreateInboundShipmentItemInput{{ProductID: prod.ID, SKU: "SNS-01", QuantityExpected: "5"}},
	})
	if err != nil {
		t.Fatalf("create cancel ASN: %v", err)
	}
	if _, err := commerce.InboundShipments().Cancel(asnCancel.ID); err != nil {
		t.Fatalf("Cancel ASN: %v", err)
	}

	// Transfer Orders
	trSup, err := commerce.TransferOrders().IsSupported()
	if err != nil || !trSup {
		t.Fatalf("TransferOrders.IsSupported expected true, got %v (err=%v)", trSup, err)
	}
	srcWhUUID := "11111111-1111-1111-1111-111111111111"
	dstWhUUID := "22222222-2222-2222-2222-222222222222"
	to, err := commerce.TransferOrders().Create(CreateTransferOrderInput{
		SourceLocationID:       locPick.ID,
		DestinationLocationID:  locStage.ID,
		SourceWarehouseID:      srcWhUUID,
		DestinationWarehouseID: dstWhUUID,
		Items: []CreateTransferOrderItemInput{
			{ProductID: prod.ID, SKU: "SNS-01", Quantity: "5"},
		},
	})
	if err != nil {
		t.Fatalf("TransferOrders.Create: %v", err)
	}
	if gotTO, err := commerce.TransferOrders().Get(to.ID); err != nil || gotTO == nil {
		t.Fatalf("TransferOrders.Get: %v", err)
	}
	if listTO, err := commerce.TransferOrders().List(nil); err != nil || len(listTO) != 1 {
		t.Fatalf("TransferOrders.List: %v", err)
	}
	if _, err := commerce.TransferOrders().Ship(to.ID); err != nil {
		t.Fatalf("TransferOrders.Ship: %v", err)
	}
	to, err = commerce.TransferOrders().ReceiveLine(to.ID, to.Items[0].ID, "3")
	if err != nil {
		t.Fatalf("TransferOrders.ReceiveLine: %v", err)
	}
	to, err = commerce.TransferOrders().CompleteReceiving(to.ID)
	if err != nil || to.Status != "received" {
		t.Fatalf("TransferOrders.CompleteReceiving: %v, status=%s", err, to.Status)
	}
	toCancel, err := commerce.TransferOrders().Create(CreateTransferOrderInput{
		SourceLocationID:       locPick.ID,
		DestinationLocationID:  locStage.ID,
		SourceWarehouseID:      srcWhUUID,
		DestinationWarehouseID: dstWhUUID,
		Items:                  []CreateTransferOrderItemInput{{ProductID: prod.ID, SKU: "SNS-01", Quantity: "2"}},
	})
	if err != nil {
		t.Fatalf("TransferOrders.Create cancel: %v", err)
	}
	if _, err := commerce.TransferOrders().Cancel(toCancel.ID); err != nil {
		t.Fatalf("TransferOrders.Cancel: %v", err)
	}
}
