package stateset

import (
	"testing"
	"time"
)

func strPtrMQ(s string) *string { return &s }
func boolPtrMQ(b bool) *bool    { return &b }
func int32PtrMQ(v int32) *int32 { return &v }
func int64PtrMQ(v int64) *int64 { return &v }

func TestManufacturingBOMWorkOrdersAndBatchesParity(t *testing.T) {
	commerce, err := New(":memory:")
	if err != nil {
		t.Fatalf("failed to create commerce: %v", err)
	}
	defer commerce.Close()

	// Product + variant (for WorkOrderStock output SKU validation)
	prod, err := commerce.Products().Create("Industrial Pump", "PUMP-BASE", 299.00, "Heavy duty pump")
	if err != nil {
		t.Fatalf("create product: %v", err)
	}
	if _, err := commerce.Products().AddVariant(prod.ID, CreateProductVariantInput{
		SKU:   "PUMP-FG-01",
		Price: "349.00",
	}); err != nil {
		t.Fatalf("add product variant: %v", err)
	}

	// Warehouse & active source + receivable output locations
	wh, err := commerce.Warehouse().CreateWarehouse(CreateWarehouseInput{
		Code:          "WH-MFG",
		Name:          "Manufacturing Plant",
		WarehouseType: "manufacturing",
	})
	if err != nil {
		t.Fatalf("create warehouse: %v", err)
	}
	srcLoc, err := commerce.Warehouse().CreateLocation(CreateLocationInput{
		WarehouseID:  wh.ID,
		Code:         strPtrMQ("MAT-01"),
		LocationType: "pick",
		IsPickable:   boolPtrMQ(true),
		IsReceivable: boolPtrMQ(true),
	})
	if err != nil {
		t.Fatalf("create source location: %v", err)
	}
	outLoc, err := commerce.Warehouse().CreateLocation(CreateLocationInput{
		WarehouseID:  wh.ID,
		Code:         strPtrMQ("FG-01"),
		LocationType: "receiving",
		IsPickable:   boolPtrMQ(true),
		IsReceivable: boolPtrMQ(true),
	})
	if err != nil {
		t.Fatalf("create output location: %v", err)
	}
	if _, err := commerce.Inventory().CreateItem("COMP-BOLT", "Stainless Bolt", 0); err != nil {
		t.Fatalf("create component inventory: %v", err)
	}
	if _, err := commerce.Inventory().CreateItem("PUMP-FG-01", "Industrial Pump FG", 0); err != nil {
		t.Fatalf("create finished-goods inventory: %v", err)
	}
	if _, err := commerce.Warehouse().AdjustInventory(AdjustLocationInventoryInput{
		LocationID: srcLoc.ID,
		SKU:        "COMP-BOLT",
		Quantity:   "100",
		Reason:     "Initial raw materials",
	}); err != nil {
		t.Fatalf("stock raw material: %v", err)
	}

	// BOM full lifecycle
	bom, err := commerce.BOM().CreateDetailed(CreateBomInput{
		ProductID:   prod.ID,
		Name:        "Pump Assembly BOM",
		Description: strPtrMQ("Rev A pump assembly"),
		Revision:    strPtrMQ("A"),
		Components: []CreateBomComponentInput{
			{
				ComponentSKU:  strPtrMQ("COMP-BOLT"),
				Name:          "Stainless Bolt",
				Quantity:      "4",
				UnitOfMeasure: strPtrMQ("each"),
				Position:      strPtrMQ("B1-B4"),
			},
		},
	})
	if err != nil {
		t.Fatalf("CreateDetailed BOM: %v", err)
	}
	byNum, err := commerce.BOM().GetByNumber(bom.BOMNumber)
	if err != nil || byNum == nil || byNum.ID != bom.ID {
		t.Fatalf("GetByNumber BOM failed: %v %+v", err, byNum)
	}
	bom, err = commerce.BOM().Update(bom.ID, UpdateBomInput{
		Revision: strPtrMQ("B"),
	})
	if err != nil || bom.Revision != "B" {
		t.Fatalf("Update BOM failed: %v %+v", err, bom)
	}
	comps, err := commerce.BOM().GetComponents(bom.ID)
	if err != nil || len(comps) != 1 {
		t.Fatalf("GetComponents expected 1, got %d (%v)", len(comps), err)
	}
	updatedComp, err := commerce.BOM().UpdateComponent(comps[0].ID, CreateBomComponentInput{
		ComponentSKU:  strPtrMQ("COMP-BOLT"),
		Name:          "Stainless Bolt M8",
		Quantity:      "6",
		UnitOfMeasure: strPtrMQ("each"),
	})
	if err != nil || updatedComp.Name != "Stainless Bolt M8" {
		t.Fatalf("UpdateComponent failed: %v %+v", err, updatedComp)
	}
	extraComp, err := commerce.BOM().AddComponent(bom.ID, "Gasket", "COMP-GASKET", 1)
	if err != nil {
		t.Fatalf("AddComponent: %v", err)
	}
	if err := commerce.BOM().RemoveComponent(extraComp.ID); err != nil {
		t.Fatalf("RemoveComponent: %v", err)
	}
	if _, err := commerce.BOM().Activate(bom.ID); err != nil {
		t.Fatalf("Activate BOM: %v", err)
	}
	forProd, err := commerce.BOM().ForProduct(prod.ID)
	if err != nil || len(forProd) != 1 {
		t.Fatalf("ForProduct expected 1, got %d (%v)", len(forProd), err)
	}
	filteredBOMs, err := commerce.BOM().ListFiltered(&BomFilter{ProductID: strPtrMQ(prod.ID)})
	if err != nil || len(filteredBOMs) != 1 {
		t.Fatalf("ListFiltered BOMs failed: %d (%v)", len(filteredBOMs), err)
	}
	bomCount, err := commerce.BOM().Count(&BomFilter{ProductID: strPtrMQ(prod.ID)})
	if err != nil || bomCount != 1 {
		t.Fatalf("Count BOMs expected 1, got %d (%v)", bomCount, err)
	}
	draftBOM, err := commerce.BOM().Create(prod.ID, "Obsolete Draft", "to delete")
	if err != nil {
		t.Fatalf("create draft BOM: %v", err)
	}
	if err := commerce.BOM().Delete(draftBOM.ID); err != nil {
		t.Fatalf("Delete BOM: %v", err)
	}

	// Work Orders full lifecycle (tasks, materials, hold/resume, queries)
	wo, err := commerce.WorkOrders().CreateDetailed(CreateWorkOrderInput{
		Stock: &WorkOrderStock{
			SourceLocationID: srcLoc.ID,
			OutputLocationID: outLoc.ID,
			OutputSKU:        "PUMP-FG-01",
		},
		ProductID:       prod.ID,
		BOMID:           strPtrMQ(bom.ID),
		WorkCenterID:    strPtrMQ("LINE-1"),
		Priority:        strPtrMQ("high"),
		QuantityToBuild: "2",
		Notes:           strPtrMQ("Batch 1 build"),
	})
	if err != nil {
		t.Fatalf("CreateDetailed work order: %v", err)
	}
	woByNum, err := commerce.WorkOrders().GetByNumber(wo.WorkOrderNumber)
	if err != nil || woByNum == nil || woByNum.ID != wo.ID {
		t.Fatalf("GetByNumber WO failed: %v %+v", err, woByNum)
	}
	wo, err = commerce.WorkOrders().Update(wo.ID, UpdateWorkOrderInput{
		Notes: strPtrMQ("Updated batch notes"),
	})
	if err != nil {
		t.Fatalf("Update WO: %v", err)
	}
	task, err := commerce.WorkOrders().AddTask(wo.ID, CreateWorkOrderTaskInput{
		Sequence:       int32PtrMQ(1),
		TaskName:       "Assemble casing",
		EstimatedHours: strPtrMQ("1.5"),
	})
	if err != nil {
		t.Fatalf("AddTask: %v", err)
	}
	task, err = commerce.WorkOrders().UpdateTask(task.ID, UpdateWorkOrderTaskInput{
		Notes: strPtrMQ("Torque to 12Nm"),
	})
	if err != nil {
		t.Fatalf("UpdateTask: %v", err)
	}
	if _, err := commerce.WorkOrders().StartTask(task.ID); err != nil {
		t.Fatalf("StartTask: %v", err)
	}
	if _, err := commerce.WorkOrders().CompleteTask(task.ID, strPtrMQ("1.25")); err != nil {
		t.Fatalf("CompleteTask: %v", err)
	}
	extraTask, err := commerce.WorkOrders().AddTask(wo.ID, CreateWorkOrderTaskInput{
		Sequence: int32PtrMQ(2),
		TaskName: "Optional polish",
	})
	if err != nil {
		t.Fatalf("AddTask extra: %v", err)
	}
	if err := commerce.WorkOrders().RemoveTask(extraTask.ID); err != nil {
		t.Fatalf("RemoveTask: %v", err)
	}
	tasks, err := commerce.WorkOrders().GetTasks(wo.ID)
	if err != nil || len(tasks) != 1 {
		t.Fatalf("GetTasks expected 1, got %d (%v)", len(tasks), err)
	}

	mat, err := commerce.WorkOrders().AddMaterial(wo.ID, AddWorkOrderMaterialInput{
		ComponentSKU:  "COMP-BOLT",
		ComponentName: "Stainless Bolt M8",
		Quantity:      "12",
	})
	if err != nil {
		t.Fatalf("AddMaterial: %v", err)
	}
	if _, err := commerce.WorkOrders().Start(wo.ID); err != nil {
		t.Fatalf("Start WO: %v", err)
	}
	if _, err := commerce.WorkOrders().Hold(wo.ID); err != nil {
		t.Fatalf("Hold WO: %v", err)
	}
	if _, err := commerce.WorkOrders().Resume(wo.ID); err != nil {
		t.Fatalf("Resume WO: %v", err)
	}
	mat, err = commerce.WorkOrders().ConsumeMaterial(mat.ID, "12")
	if err != nil {
		t.Fatalf("ConsumeMaterial: %v", err)
	}
	mats, err := commerce.WorkOrders().GetMaterials(wo.ID)
	if err != nil || len(mats) < 1 {
		t.Fatalf("GetMaterials failed: %d (%v)", len(mats), err)
	}
	if _, err := commerce.WorkOrders().Complete(wo.ID, 2); err != nil {
		t.Fatalf("Complete WO: %v", err)
	}
	woCount, err := commerce.WorkOrders().Count(&WorkOrderFilter{ProductID: strPtrMQ(prod.ID)})
	if err != nil || woCount != 1 {
		t.Fatalf("Count WOs expected 1, got %d (%v)", woCount, err)
	}
	if list, err := commerce.WorkOrders().ListFiltered(&WorkOrderFilter{BOMID: strPtrMQ(bom.ID)}); err != nil || len(list) != 1 {
		t.Fatalf("ListFiltered WOs failed: %d (%v)", len(list), err)
	}
	if list, err := commerce.WorkOrders().ForProduct(prod.ID); err != nil || len(list) != 1 {
		t.Fatalf("ForProduct WOs failed: %d (%v)", len(list), err)
	}
	if list, err := commerce.WorkOrders().ForBOM(bom.ID); err != nil || len(list) != 1 {
		t.Fatalf("ForBOM WOs failed: %d (%v)", len(list), err)
	}

	// Deletable planned work orders for Production Batches lifecycle
	wo2, err := commerce.WorkOrders().CreateDetailed(CreateWorkOrderInput{
		ProductID:       prod.ID,
		QuantityToBuild: "1",
	})
	if err != nil {
		t.Fatalf("create second WO: %v", err)
	}
	wo3, err := commerce.WorkOrders().CreateDetailed(CreateWorkOrderInput{
		ProductID:       prod.ID,
		QuantityToBuild: "2",
	})
	if err != nil {
		t.Fatalf("create third WO: %v", err)
	}

	// Production Batches full lifecycle
	supported, err := commerce.ProductionBatches().IsSupported()
	if err != nil || !supported {
		t.Fatalf("ProductionBatches IsSupported failed: supported=%v err=%v", supported, err)
	}
	batch, err := commerce.ProductionBatches().Create(CreateProductionBatchInput{
		Name:         "Spring Run 2026",
		WorkOrderIDs: []string{wo2.ID},
		Notes:        strPtrMQ("Initial batch"),
	})
	if err != nil {
		t.Fatalf("Create production batch: %v", err)
	}
	gotBatch, err := commerce.ProductionBatches().Get(batch.ID)
	if err != nil || gotBatch == nil || gotBatch.ID != batch.ID {
		t.Fatalf("Get production batch failed: %v %+v", err, gotBatch)
	}
	batch, err = commerce.ProductionBatches().Update(batch.ID, UpdateProductionBatchInput{
		Notes: strPtrMQ("Updated run notes"),
	})
	if err != nil {
		t.Fatalf("Update production batch: %v", err)
	}
	batch, err = commerce.ProductionBatches().AddWorkOrders(batch.ID, []string{wo3.ID})
	if err != nil || len(batch.WorkOrderIDs) != 2 {
		t.Fatalf("AddWorkOrders expected 2, got %+v (%v)", batch, err)
	}
	batch, err = commerce.ProductionBatches().RemoveWorkOrder(batch.ID, wo3.ID)
	if err != nil || len(batch.WorkOrderIDs) != 1 {
		t.Fatalf("RemoveWorkOrder expected 1, got %+v (%v)", batch, err)
	}
	batches, err := commerce.ProductionBatches().List(&ProductionBatchFilter{})
	if err != nil || len(batches) != 1 {
		t.Fatalf("List production batches failed: %d (%v)", len(batches), err)
	}
	if err := commerce.ProductionBatches().Delete(batch.ID); err != nil {
		t.Fatalf("Delete production batch: %v", err)
	}
	if err := commerce.WorkOrders().Delete(wo2.ID); err != nil {
		t.Fatalf("Delete planned WO 2: %v", err)
	}
	if err := commerce.WorkOrders().Delete(wo3.ID); err != nil {
		t.Fatalf("Delete planned WO 3: %v", err)
	}
}

func TestQualityBackordersAndWarrantiesParity(t *testing.T) {
	commerce, err := New(":memory:")
	if err != nil {
		t.Fatalf("failed to create commerce: %v", err)
	}
	defer commerce.Close()

	// Quality: defect codes, inspections, NCRs, quality holds
	dc, err := commerce.Quality().CreateDefectCode(CreateDefectCodeInput{
		Code:     "DEF-SCRATCH",
		Name:     "Surface Scratch",
		Category: "cosmetic",
		Severity: "minor",
	})
	if err != nil {
		t.Fatalf("CreateDefectCode: %v", err)
	}
	gotDC, err := commerce.Quality().GetDefectCode("DEF-SCRATCH")
	if err != nil || gotDC == nil || gotDC.ID != dc.ID {
		t.Fatalf("GetDefectCode failed: %v %+v", err, gotDC)
	}
	if list, err := commerce.Quality().ListDefectCodes("cosmetic"); err != nil || len(list) != 1 {
		t.Fatalf("ListDefectCodes failed: %d (%v)", len(list), err)
	}
	if err := commerce.Quality().DeactivateDefectCode(dc.ID); err != nil {
		t.Fatalf("DeactivateDefectCode: %v", err)
	}

	refID := "11111111-1111-4111-8111-111111111111"
	insp, err := commerce.Quality().CreateInspection(CreateInspectionInput{
		InspectionType: "receiving",
		ReferenceType:  "purchase_order",
		ReferenceID:    refID,
		InspectorID:    strPtrMQ("qa-1"),
		Items: []CreateInspectionItemInput{
			{SKU: "QA-SKU-1", QuantityToInspect: "10"},
		},
	})
	if err != nil {
		t.Fatalf("CreateInspection: %v", err)
	}
	if got, err := commerce.Quality().GetInspection(insp.ID); err != nil || got == nil {
		t.Fatalf("GetInspection failed: %v", err)
	}
	if got, err := commerce.Quality().GetInspectionByNumber(insp.InspectionNumber); err != nil || got == nil {
		t.Fatalf("GetInspectionByNumber failed: %v", err)
	}
	if pending, err := commerce.Quality().GetPendingInspections(); err != nil || len(pending) < 1 {
		t.Fatalf("GetPendingInspections failed: %d (%v)", len(pending), err)
	}
	if _, err := commerce.Quality().UpdateInspection(insp.ID, UpdateInspectionInput{
		Notes: strPtrMQ("Priority check"),
	}); err != nil {
		t.Fatalf("UpdateInspection: %v", err)
	}
	if _, err := commerce.Quality().StartInspection(insp.ID); err != nil {
		t.Fatalf("StartInspection: %v", err)
	}
	items, err := commerce.Quality().GetInspectionItems(insp.ID)
	if err != nil || len(items) != 1 {
		t.Fatalf("GetInspectionItems expected 1, got %d (%v)", len(items), err)
	}
	if _, err := commerce.Quality().RecordInspectionResult(RecordInspectionResultInput{
		ItemID:         items[0].ID,
		QuantityPassed: "10",
		QuantityFailed: "0",
		Result:         "pass",
		DefectCodes:    []string{},
	}); err != nil {
		t.Fatalf("RecordInspectionResult: %v", err)
	}
	if _, err := commerce.Quality().CompleteInspection(insp.ID); err != nil {
		t.Fatalf("CompleteInspection: %v", err)
	}
	if list, err := commerce.Quality().ListInspections(&InspectionFilter{}); err != nil || len(list) != 1 {
		t.Fatalf("ListInspections failed: %d (%v)", len(list), err)
	}
	if cnt, err := commerce.Quality().CountInspections(&InspectionFilter{}); err != nil || cnt != 1 {
		t.Fatalf("CountInspections failed: %d (%v)", cnt, err)
	}
	pendingInsp, err := commerce.Quality().CreateInspection(CreateInspectionInput{
		InspectionType: "random",
		ReferenceType:  "audit",
		ReferenceID:    refID,
	})
	if err != nil {
		t.Fatalf("create deletable inspection: %v", err)
	}
	if err := commerce.Quality().DeleteInspection(pendingInsp.ID); err != nil {
		t.Fatalf("DeleteInspection: %v", err)
	}

	// NCRs
	ncr, err := commerce.Quality().CreateNCR(CreateNonConformanceInput{
		InspectionID:     strPtrMQ(insp.ID),
		Source:           "inspection",
		Severity:         "major",
		SKU:              "QA-SKU-1",
		QuantityAffected: "2",
		Description:      "Dimension out of tolerance",
	})
	if err != nil {
		t.Fatalf("CreateNCR: %v", err)
	}
	if got, err := commerce.Quality().GetNCR(ncr.ID); err != nil || got == nil {
		t.Fatalf("GetNCR failed: %v", err)
	}
	if got, err := commerce.Quality().GetNCRByNumber(ncr.NCRNumber); err != nil || got == nil {
		t.Fatalf("GetNCRByNumber failed: %v", err)
	}
	if open, err := commerce.Quality().GetOpenNCRs(); err != nil || len(open) != 1 {
		t.Fatalf("GetOpenNCRs failed: %d (%v)", len(open), err)
	}
	if _, err := commerce.Quality().UpdateNCR(ncr.ID, UpdateNonConformanceInput{
		RootCause:        strPtrMQ("Calibration drift"),
		CorrectiveAction: strPtrMQ("Recalibrated lathe"),
		Disposition:      strPtrMQ("rework"),
	}); err != nil {
		t.Fatalf("UpdateNCR: %v", err)
	}
	if _, err := commerce.Quality().CloseNCR(ncr.ID); err != nil {
		t.Fatalf("CloseNCR: %v", err)
	}
	ncr2, err := commerce.Quality().CreateNCR(CreateNonConformanceInput{
		Source:           "internal_audit",
		Severity:         "minor",
		SKU:              "QA-SKU-1",
		QuantityAffected: "1",
		Description:      "Duplicate entry",
	})
	if err != nil {
		t.Fatalf("create second NCR: %v", err)
	}
	if _, err := commerce.Quality().CancelNCR(ncr2.ID); err != nil {
		t.Fatalf("CancelNCR: %v", err)
	}
	if list, err := commerce.Quality().ListNCRs(&NonConformanceFilter{}); err != nil || len(list) != 2 {
		t.Fatalf("ListNCRs expected 2, got %d (%v)", len(list), err)
	}
	if cnt, err := commerce.Quality().CountNCRs(&NonConformanceFilter{}); err != nil || cnt != 2 {
		t.Fatalf("CountNCRs expected 2, got %d (%v)", cnt, err)
	}

	// Quality Holds
	hold, err := commerce.Quality().CreateHold(CreateQualityHoldInput{
		SKU:       "QA-SKU-1",
		LotNumber: strPtrMQ("LOT-QA-1"),
		Quantity:  "5",
		Reason:    "Awaiting lab signoff",
		HoldType:  "quality_inspection",
		PlacedBy:  "qa_lead",
	})
	if err != nil {
		t.Fatalf("CreateHold: %v", err)
	}
	if got, err := commerce.Quality().GetHold(hold.ID); err != nil || got == nil {
		t.Fatalf("GetHold failed: %v", err)
	}
	if list, err := commerce.Quality().GetActiveHolds(); err != nil || len(list) != 1 {
		t.Fatalf("GetActiveHolds failed: %d (%v)", len(list), err)
	}
	if list, err := commerce.Quality().GetActiveHoldsForSKU("QA-SKU-1"); err != nil || len(list) != 1 {
		t.Fatalf("GetActiveHoldsForSKU failed: %d (%v)", len(list), err)
	}
	if list, err := commerce.Quality().GetActiveHoldsForLot("LOT-QA-1"); err != nil || len(list) != 1 {
		t.Fatalf("GetActiveHoldsForLot failed: %d (%v)", len(list), err)
	}
	if cnt, err := commerce.Quality().CountActiveHolds(); err != nil || cnt != 1 {
		t.Fatalf("CountActiveHolds failed: %d (%v)", cnt, err)
	}
	if _, err := commerce.Quality().ReleaseHold(hold.ID, ReleaseQualityHoldInput{
		ReleasedBy:   "qa_manager",
		ReleaseNotes: strPtrMQ("Lab passed"),
	}); err != nil {
		t.Fatalf("ReleaseHold: %v", err)
	}
	if list, err := commerce.Quality().ListHolds(&QualityHoldFilter{}); err != nil || len(list) != 1 {
		t.Fatalf("ListHolds failed: %d (%v)", len(list), err)
	}

	// Backorders full lifecycle
	cust, err := commerce.Customers().Create("bo@example.com", "Bo", "Buyer", "")
	if err != nil {
		t.Fatalf("create customer: %v", err)
	}
	cust2, err := commerce.Customers().Create("bo2@example.com", "Ada", "Transfer", "")
	if err != nil {
		t.Fatalf("create customer 2: %v", err)
	}
	if _, err := commerce.Inventory().CreateItem("BO-SKU-1", "Backorder Item", 20); err != nil {
		t.Fatalf("create inventory for backorder: %v", err)
	}
	orderID := "22222222-2222-4222-8222-222222222222"
	bo, err := commerce.Backorder().CreateBackorder(CreateBackorderInput{
		OrderID:    orderID,
		CustomerID: cust.ID,
		SKU:        "BO-SKU-1",
		Quantity:   "10",
		Priority:   strPtrMQ("high"),
	})
	if err != nil {
		t.Fatalf("CreateBackorder: %v", err)
	}
	if got, err := commerce.Backorder().GetBackorder(bo.ID); err != nil || got == nil {
		t.Fatalf("GetBackorder failed: %v", err)
	}
	if got, err := commerce.Backorder().GetBackorderByNumber(bo.BackorderNumber); err != nil || got == nil {
		t.Fatalf("GetBackorderByNumber failed: %v", err)
	}
	if _, err := commerce.Backorder().UpdateBackorder(bo.ID, UpdateBackorderInput{
		Priority: strPtrMQ("critical"),
		Notes:    strPtrMQ("Expedite"),
	}); err != nil {
		t.Fatalf("UpdateBackorder: %v", err)
	}
	if list, err := commerce.Backorder().ListBackorders(&BackorderFilter{SKU: strPtrMQ("BO-SKU-1")}); err != nil || len(list) != 1 {
		t.Fatalf("ListBackorders failed: %d (%v)", len(list), err)
	}
	if list, err := commerce.Backorder().GetBackordersForOrder(orderID); err != nil || len(list) != 1 {
		t.Fatalf("GetBackordersForOrder failed: %d (%v)", len(list), err)
	}
	if list, err := commerce.Backorder().GetBackordersForCustomer(cust.ID); err != nil || len(list) != 1 {
		t.Fatalf("GetBackordersForCustomer failed: %d (%v)", len(list), err)
	}
	if list, err := commerce.Backorder().GetBackordersForSKU("BO-SKU-1"); err != nil || len(list) != 1 {
		t.Fatalf("GetBackordersForSKU failed: %d (%v)", len(list), err)
	}
	if pendingCnt, err := commerce.Backorder().CountPending(); err != nil || pendingCnt < 1 {
		t.Fatalf("CountPending failed: %d (%v)", pendingCnt, err)
	}
	alloc, err := commerce.Backorder().AllocateBackorder(AllocateBackorderInput{
		BackorderID: bo.ID,
		Quantity:    "4",
	})
	if err != nil {
		t.Fatalf("AllocateBackorder: %v", err)
	}
	if allocs, err := commerce.Backorder().GetAllocations(bo.ID); err != nil || len(allocs) != 1 {
		t.Fatalf("GetAllocations failed: %d (%v)", len(allocs), err)
	}
	if _, err := commerce.Backorder().ConfirmAllocation(alloc.ID); err != nil {
		t.Fatalf("ConfirmAllocation: %v", err)
	}
	if _, err := commerce.Backorder().ReleaseAllocation(alloc.ID); err != nil {
		t.Fatalf("ReleaseAllocation: %v", err)
	}
	if _, err := commerce.Backorder().ExpireAllocations(); err != nil {
		t.Fatalf("ExpireAllocations: %v", err)
	}
	if autoAllocs, err := commerce.Backorder().AutoAllocateInventory("BO-SKU-1"); err != nil || len(autoAllocs) < 1 {
		t.Fatalf("AutoAllocateInventory failed: %d (%v)", len(autoAllocs), err)
	}
	if _, err := commerce.Backorder().FulfillBackorder(FulfillBackorderInput{
		BackorderID: bo.ID,
		Quantity:    "10",
		SourceType:  "inventory",
		FulfilledBy: strPtrMQ("ops_user"),
	}); err != nil {
		t.Fatalf("FulfillBackorder: %v", err)
	}
	if hist, err := commerce.Backorder().GetFulfillmentHistory(bo.ID); err != nil || len(hist) != 1 {
		t.Fatalf("GetFulfillmentHistory failed: %d (%v)", len(hist), err)
	}
	if summary, err := commerce.Backorder().GetSummary(); err != nil || summary == nil {
		t.Fatalf("GetSummary failed: %v", err)
	}
	if _, err := commerce.Backorder().GetSKUSummary("BO-SKU-1"); err != nil {
		t.Fatalf("GetSKUSummary failed: %v", err)
	}
	if _, err := commerce.Backorder().GetOverdueBackorders(); err != nil {
		t.Fatalf("GetOverdueBackorders failed: %v", err)
	}
	boCancel, err := commerce.Backorder().CreateBackorder(CreateBackorderInput{
		OrderID:    orderID,
		CustomerID: cust.ID,
		SKU:        "BO-SKU-1",
		Quantity:   "2",
	})
	if err != nil {
		t.Fatalf("create cancellable backorder: %v", err)
	}
	if _, err := commerce.Backorder().CancelBackorder(boCancel.ID); err != nil {
		t.Fatalf("CancelBackorder: %v", err)
	}

	// Warranties v2 full lifecycle
	w, err := commerce.Warranties().CreateDetailed(CreateWarrantyInput{
		CustomerID:          cust.ID,
		OrderID:             strPtrMQ(orderID),
		SKU:                 strPtrMQ("BO-SKU-1"),
		SerialNumber:        strPtrMQ("SN-WTY-001"),
		WarrantyType:        strPtrMQ("extended"),
		DurationMonths:      int32PtrMQ(24),
		CoverageDescription: strPtrMQ("Full parts & labor"),
	})
	if err != nil {
		t.Fatalf("CreateDetailed warranty: %v", err)
	}
	if got, err := commerce.Warranties().GetByNumber(w.WarrantyNumber); err != nil || got == nil {
		t.Fatalf("GetByNumber warranty failed: %v", err)
	}
	if got, err := commerce.Warranties().GetBySerial("SN-WTY-001"); err != nil || got == nil {
		t.Fatalf("GetBySerial warranty failed: %v", err)
	}
	if _, err := commerce.Warranties().Update(w.ID, UpdateWarrantyInput{
		Notes: strPtrMQ("Registered online"),
	}); err != nil {
		t.Fatalf("Update warranty: %v", err)
	}
	if valid, err := commerce.Warranties().IsValid(w.ID); err != nil || !valid {
		t.Fatalf("IsValid expected true, got %v (%v)", valid, err)
	}
	if list, err := commerce.Warranties().ListFiltered(&WarrantyFilter{CustomerID: strPtrMQ(cust.ID)}); err != nil || len(list) != 1 {
		t.Fatalf("ListFiltered warranties failed: %d (%v)", len(list), err)
	}
	if list, err := commerce.Warranties().ForCustomer(cust.ID); err != nil || len(list) != 1 {
		t.Fatalf("ForCustomer warranties failed: %d (%v)", len(list), err)
	}
	if list, err := commerce.Warranties().ForOrder(orderID); err != nil || len(list) != 1 {
		t.Fatalf("ForOrder warranties failed: %d (%v)", len(list), err)
	}
	if cnt, err := commerce.Warranties().Count(&WarrantyFilter{}); err != nil || cnt != 1 {
		t.Fatalf("Count warranties failed: %d (%v)", cnt, err)
	}
	claim, err := commerce.Warranties().CreateClaimDetailed(CreateWarrantyClaimInput{
		WarrantyID:       w.ID,
		IssueDescription: "Power button stuck",
		ContactEmail:     strPtrMQ("bo@example.com"),
	})
	if err != nil {
		t.Fatalf("CreateClaimDetailed: %v", err)
	}
	if got, err := commerce.Warranties().GetClaim(claim.ID); err != nil || got == nil {
		t.Fatalf("GetClaim failed: %v", err)
	}
	if got, err := commerce.Warranties().GetClaimByNumber(claim.ClaimNumber); err != nil || got == nil {
		t.Fatalf("GetClaimByNumber failed: %v", err)
	}
	if _, err := commerce.Warranties().UpdateClaim(claim.ID, UpdateWarrantyClaimInput{
		InternalNotes: strPtrMQ("Verified receipt"),
	}); err != nil {
		t.Fatalf("UpdateClaim: %v", err)
	}
	if list, err := commerce.Warranties().GetClaims(w.ID); err != nil || len(list) != 1 {
		t.Fatalf("GetClaims failed: %d (%v)", len(list), err)
	}
	if list, err := commerce.Warranties().ListClaims(&WarrantyClaimFilter{WarrantyID: strPtrMQ(w.ID)}); err != nil || len(list) != 1 {
		t.Fatalf("ListClaims failed: %d (%v)", len(list), err)
	}
	if cnt, err := commerce.Warranties().CountClaims(&WarrantyClaimFilter{}); err != nil || cnt != 1 {
		t.Fatalf("CountClaims failed: %d (%v)", cnt, err)
	}
	if _, err := commerce.Warranties().CancelClaim(claim.ID); err != nil {
		t.Fatalf("CancelClaim: %v", err)
	}
	if _, err := commerce.Warranties().Transfer(w.ID, cust2.ID); err != nil {
		t.Fatalf("Transfer warranty: %v", err)
	}
	if _, err := commerce.Warranties().Expire(w.ID); err != nil {
		t.Fatalf("Expire warranty: %v", err)
	}
	wVoid, err := commerce.Warranties().CreateDetailed(CreateWarrantyInput{
		CustomerID: cust.ID,
	})
	if err != nil {
		t.Fatalf("create voidable warranty: %v", err)
	}
	if _, err := commerce.Warranties().Void(wVoid.ID); err != nil {
		t.Fatalf("Void warranty: %v", err)
	}
}

func TestLotsSerialsAndCostAccountingParity(t *testing.T) {
	commerce, err := New(":memory:")
	if err != nil {
		t.Fatalf("failed to create commerce: %v", err)
	}
	defer commerce.Close()

	wh1, err := commerce.Warehouse().CreateWarehouse(CreateWarehouseInput{
		Code:          "WH-TR-1",
		Name:          "Traceability Hub 1",
		WarehouseType: "distribution",
	})
	if err != nil {
		t.Fatalf("create wh1: %v", err)
	}
	wh2, err := commerce.Warehouse().CreateWarehouse(CreateWarehouseInput{
		Code:          "WH-TR-2",
		Name:          "Traceability Hub 2",
		WarehouseType: "distribution",
	})
	if err != nil {
		t.Fatalf("create wh2: %v", err)
	}

	// Lots full lifecycle
	expSoon := time.Now().UTC().Add(15 * 24 * time.Hour).Format(time.RFC3339)
	lot, err := commerce.Lots().Create(CreateLotInput{
		LotNumber:         strPtrMQ("LOT-GO-001"),
		SKU:               "CHEM-001",
		Quantity:          "100",
		ExpirationDate:    strPtrMQ(expSoon),
		InitialLocationID: int32PtrMQ(wh1.ID),
	})
	if err != nil {
		t.Fatalf("Create lot: %v", err)
	}
	if got, err := commerce.Lots().Get(lot.ID); err != nil || got == nil {
		t.Fatalf("Get lot failed: %v", err)
	}
	if got, err := commerce.Lots().GetByNumber("LOT-GO-001"); err != nil || got == nil {
		t.Fatalf("GetByNumber lot failed: %v", err)
	}
	if _, err := commerce.Lots().Update(lot.ID, UpdateLotInput{Notes: strPtrMQ("Verified COA")}); err != nil {
		t.Fatalf("Update lot: %v", err)
	}
	if list, err := commerce.Lots().List(&LotFilter{SKU: strPtrMQ("CHEM-001")}); err != nil || len(list) != 1 {
		t.Fatalf("List lots failed: %d (%v)", len(list), err)
	}
	if cnt, err := commerce.Lots().Count(&LotFilter{SKU: strPtrMQ("CHEM-001")}); err != nil || cnt != 1 {
		t.Fatalf("Count lots failed: %d (%v)", cnt, err)
	}
	if active, err := commerce.Lots().GetActiveLots("CHEM-001"); err != nil || len(active) != 1 {
		t.Fatalf("GetActiveLots failed: %d (%v)", len(active), err)
	}
	if avail, err := commerce.Lots().GetAvailableLotsForSKU("CHEM-001"); err != nil || len(avail) != 1 {
		t.Fatalf("GetAvailableLotsForSKU failed: %d (%v)", len(avail), err)
	}
	if expiring, err := commerce.Lots().GetExpiringLots(30); err != nil || len(expiring) < 1 {
		t.Fatalf("GetExpiringLots failed: %d (%v)", len(expiring), err)
	}
	if _, err := commerce.Lots().GetExpiredLots(); err != nil {
		t.Fatalf("GetExpiredLots: %v", err)
	}
	if _, err := commerce.Lots().ExpireLots(); err != nil {
		t.Fatalf("ExpireLots: %v", err)
	}
	if _, err := commerce.Lots().ReleaseExpiredReservations(""); err != nil {
		t.Fatalf("ReleaseExpiredReservations: %v", err)
	}

	// Adjust, reserve, release, reserve+confirm, consume, transfer, split, merge, genealogy, certificates, trace
	if _, err := commerce.Lots().Adjust(AdjustLotInput{
		LotID:          lot.ID,
		QuantityChange: "10",
		Reason:         "Cycle count gain",
		LocationID:     int32PtrMQ(wh1.ID),
	}); err != nil {
		t.Fatalf("Adjust lot: %v", err)
	}
	refID := "33333333-3333-4333-8333-333333333333"
	resID, err := commerce.Lots().Reserve(ReserveLotInput{
		LotID:            lot.ID,
		Quantity:         "5",
		ReferenceType:    "order",
		ReferenceID:      refID,
		ExpiresInSeconds: int64PtrMQ(3600),
	})
	if err != nil || resID == "" {
		t.Fatalf("Reserve lot failed: %s (%v)", resID, err)
	}
	if err := commerce.Lots().ReleaseReservation(resID); err != nil {
		t.Fatalf("ReleaseReservation lot: %v", err)
	}
	resID2, err := commerce.Lots().Reserve(ReserveLotInput{
		LotID:         lot.ID,
		Quantity:      "5",
		ReferenceType: "order",
		ReferenceID:   refID,
	})
	if err != nil {
		t.Fatalf("Reserve lot 2: %v", err)
	}
	if _, err := commerce.Lots().ConfirmReservation(resID2); err != nil {
		t.Fatalf("ConfirmReservation lot: %v", err)
	}
	if _, err := commerce.Lots().Consume(ConsumeLotInput{
		LotID:         lot.ID,
		Quantity:      "5",
		ReferenceType: "work_order",
		ReferenceID:   refID,
		LocationID:    int32PtrMQ(wh1.ID),
	}); err != nil {
		t.Fatalf("Consume lot: %v", err)
	}
	if _, err := commerce.Lots().Transfer(TransferLotInput{
		LotID:          lot.ID,
		Quantity:       "10",
		FromLocationID: wh1.ID,
		ToLocationID:   wh2.ID,
		Reason:         strPtrMQ("Regional rebalance"),
	}); err != nil {
		t.Fatalf("Transfer lot: %v", err)
	}
	if locs, err := commerce.Lots().GetLocations(lot.ID); err != nil || len(locs) < 1 {
		t.Fatalf("GetLocations failed: %d (%v)", len(locs), err)
	}
	if qtyAtLoc, err := commerce.Lots().GetQuantityAtLocation(lot.ID, wh2.ID); err != nil || qtyAtLoc == nil {
		t.Fatalf("GetQuantityAtLocation failed: %v (%v)", qtyAtLoc, err)
	}
	childLot, err := commerce.Lots().Split(SplitLotInput{
		LotID:        lot.ID,
		Quantity:     "10",
		NewLotNumber: strPtrMQ("LOT-GO-001B"),
		Reason:       strPtrMQ("Split for customer"),
	})
	if err != nil {
		t.Fatalf("Split lot: %v", err)
	}
	if parents, err := commerce.Lots().GetParents(childLot.ID); err != nil || len(parents) != 1 {
		t.Fatalf("GetParents failed: %d (%v)", len(parents), err)
	}
	if children, err := commerce.Lots().GetChildren(lot.ID); err != nil || len(children) != 1 {
		t.Fatalf("GetChildren failed: %d (%v)", len(children), err)
	}
	lotExtra, err := commerce.Lots().Create(CreateLotInput{
		LotNumber:         strPtrMQ("LOT-GO-002"),
		SKU:               "CHEM-001",
		Quantity:          "20",
		InitialLocationID: int32PtrMQ(wh1.ID),
	})
	if err != nil {
		t.Fatalf("create second lot for merge: %v", err)
	}
	if _, err := commerce.Lots().Merge(MergeLotsInput{
		SourceLotIDs:    []string{childLot.ID, lotExtra.ID},
		TargetLotNumber: strPtrMQ("LOT-GO-MERGED"),
		Reason:          strPtrMQ("Consolidate"),
	}); err != nil {
		t.Fatalf("Merge lots: %v", err)
	}
	cert, err := commerce.Lots().AddCertificate(AddLotCertificateInput{
		LotID:             lot.ID,
		CertificateType:   "coa",
		CertificateNumber: strPtrMQ("COA-2026-1"),
		IssuedBy:          strPtrMQ("QA Lab"),
	})
	if err != nil {
		t.Fatalf("AddCertificate: %v", err)
	}
	if certs, err := commerce.Lots().GetCertificates(lot.ID); err != nil || len(certs) != 1 {
		t.Fatalf("GetCertificates failed: %d (%v)", len(certs), err)
	}
	if err := commerce.Lots().DeleteCertificate(cert.ID); err != nil {
		t.Fatalf("DeleteCertificate: %v", err)
	}
	if txs, err := commerce.Lots().GetTransactions(lot.ID, 50); err != nil || len(txs) < 1 {
		t.Fatalf("GetTransactions failed: %d (%v)", len(txs), err)
	}
	if tr, err := commerce.Lots().Trace(lot.ID); err != nil || tr == nil {
		t.Fatalf("Trace lot failed: %v", err)
	}
	if _, err := commerce.Lots().Quarantine(lot.ID, "Temp excursion"); err != nil {
		t.Fatalf("Quarantine lot: %v", err)
	}
	if qLots, err := commerce.Lots().GetQuarantined(); err != nil || len(qLots) != 1 {
		t.Fatalf("GetQuarantined failed: %d (%v)", len(qLots), err)
	}
	if _, err := commerce.Lots().ReleaseQuarantine(lot.ID); err != nil {
		t.Fatalf("ReleaseQuarantine lot: %v", err)
	}
	lotBatch, err := commerce.Lots().CreateBatch([]CreateLotInput{
		{LotNumber: strPtrMQ("LOT-BATCH-1"), SKU: "CHEM-002", Quantity: "15"},
	})
	if err != nil || lotBatch.SuccessCount != 1 {
		t.Fatalf("CreateBatch lots failed: %+v (%v)", lotBatch, err)
	}
	if fetched, err := commerce.Lots().GetBatch([]string{lotBatch.Succeeded[0].ID}); err != nil || len(fetched) != 1 {
		t.Fatalf("GetBatch lots failed: %d (%v)", len(fetched), err)
	}
	if err := commerce.Lots().Delete(lotBatch.Succeeded[0].ID); err != nil {
		t.Fatalf("Delete unused lot: %v", err)
	}

	// Serials full lifecycle (matching SKU lot so sellability guard validates lot/SKU alignment)
	serialLot, err := commerce.Lots().Create(CreateLotInput{
		LotNumber:         strPtrMQ("LOT-LAPTOP-001"),
		SKU:               "LAPTOP-15",
		Quantity:          "10",
		InitialLocationID: int32PtrMQ(wh1.ID),
	})
	if err != nil {
		t.Fatalf("create matching lot for serials: %v", err)
	}
	cust, err := commerce.Customers().Create("serial@example.com", "Sam", "Serial", "")
	if err != nil {
		t.Fatalf("create customer for serial: %v", err)
	}
	sn, err := commerce.Serials().Create(CreateSerialNumberInput{
		Serial:    strPtrMQ("SN-GO-1001"),
		SKU:       "LAPTOP-15",
		LotID:     strPtrMQ(serialLot.ID),
		LotNumber: strPtrMQ(serialLot.LotNumber),
	})
	if err != nil {
		t.Fatalf("Create serial: %v", err)
	}
	bulk, err := commerce.Serials().CreateBulk(CreateSerialNumbersBulkInput{
		SKU:      "LAPTOP-15",
		Quantity: 2,
		Prefix:   strPtrMQ("LPT"),
		LotID:    strPtrMQ(serialLot.ID),
	})
	if err != nil || len(bulk) != 2 {
		t.Fatalf("CreateBulk serials failed: %d (%v)", len(bulk), err)
	}
	if got, err := commerce.Serials().Get(sn.ID); err != nil || got == nil {
		t.Fatalf("Get serial failed: %v", err)
	}
	if got, err := commerce.Serials().GetBySerial("SN-GO-1001"); err != nil || got == nil {
		t.Fatalf("GetBySerial failed: %v", err)
	}
	if avail, err := commerce.Serials().IsAvailable("SN-GO-1001"); err != nil || !avail {
		t.Fatalf("IsAvailable expected true, got %v (%v)", avail, err)
	}
	if ship, err := commerce.Serials().CanShip("SN-GO-1001"); err != nil || !ship {
		t.Fatalf("CanShip expected true, got %v (%v)", ship, err)
	}
	if _, err := commerce.Serials().Update(sn.ID, UpdateSerialNumberInput{Notes: strPtrMQ("QA checked")}); err != nil {
		t.Fatalf("Update serial: %v", err)
	}
	if list, err := commerce.Serials().List(&SerialFilter{SKU: strPtrMQ("LAPTOP-15")}); err != nil || len(list) != 3 {
		t.Fatalf("List serials expected 3, got %d (%v)", len(list), err)
	}
	if cnt, err := commerce.Serials().Count(&SerialFilter{SKU: strPtrMQ("LAPTOP-15")}); err != nil || cnt != 3 {
		t.Fatalf("Count serials expected 3, got %d (%v)", cnt, err)
	}
	if availList, err := commerce.Serials().GetAvailable("LAPTOP-15", 10); err != nil || len(availList) != 3 {
		t.Fatalf("GetAvailable serials failed: %d (%v)", len(availList), err)
	}
	if forLot, err := commerce.Serials().GetForLot(serialLot.ID); err != nil || len(forLot) != 3 {
		t.Fatalf("GetForLot serials failed: %d (%v)", len(forLot), err)
	}
	if _, err := commerce.Serials().MoveSerial(MoveSerialInput{
		SerialID:     sn.ID,
		ToLocationID: wh1.ID,
		PerformedBy:  strPtrMQ("ops"),
	}); err != nil {
		t.Fatalf("MoveSerial: %v", err)
	}
	sRes, err := commerce.Serials().Reserve(ReserveSerialNumberInput{
		SerialID:         sn.ID,
		ReferenceType:    "order",
		ReferenceID:      refID,
		ExpiresInSeconds: int64PtrMQ(3600),
	})
	if err != nil {
		t.Fatalf("Reserve serial: %v", err)
	}
	if gotRes, err := commerce.Serials().GetReservation(sRes.ID); err != nil || gotRes == nil {
		t.Fatalf("GetReservation serial failed: %v", err)
	}
	if err := commerce.Serials().ConfirmReservation(sRes.ID); err != nil {
		t.Fatalf("ConfirmReservation serial: %v", err)
	}
	if err := commerce.Serials().ReleaseReservation(sRes.ID); err != nil {
		t.Fatalf("ReleaseReservation serial: %v", err)
	}
	if _, err := commerce.Serials().ReleaseExpiredReservations(""); err != nil {
		t.Fatalf("ReleaseExpiredReservations serials: %v", err)
	}
	if _, err := commerce.Serials().Quarantine(sn.ID, "Check"); err != nil {
		t.Fatalf("Quarantine serial: %v", err)
	}
	if _, err := commerce.Serials().ReleaseQuarantine(sn.ID); err != nil {
		t.Fatalf("ReleaseQuarantine serial: %v", err)
	}
	if qCnt, err := commerce.Serials().QuarantineForLot(serialLot.ID, "Lot hold"); err != nil || qCnt < 1 {
		t.Fatalf("QuarantineForLot failed: %d (%v)", qCnt, err)
	}
	if rCnt, err := commerce.Serials().ReleaseQuarantineForLot(serialLot.ID); err != nil || rCnt < 1 {
		t.Fatalf("ReleaseQuarantineForLot failed: %d (%v)", rCnt, err)
	}
	if _, err := commerce.Serials().MarkShipped(sn.ID, refID); err != nil {
		t.Fatalf("MarkShipped serial: %v", err)
	}
	if _, err := commerce.Serials().MarkSold(sn.ID, cust.ID, strPtrMQ(refID)); err != nil {
		t.Fatalf("MarkSold serial: %v", err)
	}
	if _, err := commerce.Serials().Activate(sn.ID); err != nil {
		t.Fatalf("Activate serial: %v", err)
	}
	if owned, err := commerce.Serials().GetForCustomer(cust.ID); err != nil || len(owned) != 1 {
		t.Fatalf("GetForCustomer serials failed: %d (%v)", len(owned), err)
	}
	if _, err := commerce.Serials().TransferOwnership(TransferSerialOwnershipInput{
		SerialID:     sn.ID,
		NewOwnerID:   cust.ID,
		NewOwnerType: "customer",
		Notes:        strPtrMQ("Ownership reconfirmed"),
	}); err != nil {
		t.Fatalf("TransferOwnership serial: %v", err)
	}
	if _, err := commerce.Serials().MarkReturned(sn.ID, refID); err != nil {
		t.Fatalf("MarkReturned serial: %v", err)
	}
	if _, err := commerce.Serials().ChangeStatus(ChangeSerialStatusInput{
		SerialID:  sn.ID,
		NewStatus: "in_service",
		Notes:     strPtrMQ("Diagnostics"),
	}); err != nil {
		t.Fatalf("ChangeStatus serial: %v", err)
	}
	if _, err := commerce.Serials().Scrap(bulk[0].ID, "Damaged"); err != nil {
		t.Fatalf("Scrap serial: %v", err)
	}
	if hist, err := commerce.Serials().GetHistory(sn.ID, &SerialHistoryFilter{}); err != nil || len(hist) < 1 {
		t.Fatalf("GetHistory serial failed: %d (%v)", len(hist), err)
	}
	if lkup, err := commerce.Serials().Lookup("SN-GO-1001"); err != nil || lkup == nil {
		t.Fatalf("Lookup serial failed: %v", err)
	}
	if val, err := commerce.Serials().Validate("SN-GO-1001"); err != nil || !val.IsValid {
		t.Fatalf("Validate serial failed: %+v (%v)", val, err)
	}
	sBatch, err := commerce.Serials().CreateBatch([]CreateSerialNumberInput{
		{Serial: strPtrMQ("SN-BATCH-1"), SKU: "LAPTOP-15"},
	})
	if err != nil || sBatch.SuccessCount != 1 {
		t.Fatalf("CreateBatch serials failed: %+v (%v)", sBatch, err)
	}
	if gotBatch, err := commerce.Serials().GetBatch([]string{sBatch.Succeeded[0].ID}); err != nil || len(gotBatch) != 1 {
		t.Fatalf("GetBatch serials failed: %d (%v)", len(gotBatch), err)
	}
	if gotBySer, err := commerce.Serials().GetBatchBySerial([]string{"SN-BATCH-1"}); err != nil || len(gotBySer) != 1 {
		t.Fatalf("GetBatchBySerial failed: %d (%v)", len(gotBySer), err)
	}
	if err := commerce.Serials().Delete(sBatch.Succeeded[0].ID); err != nil {
		t.Fatalf("Delete unused serial: %v", err)
	}

	// Cost Accounting full lifecycle on a clean in-memory store so valuation checks only see costed SKUs
	costCommerce, err := New(":memory:")
	if err != nil {
		t.Fatalf("failed to create cost accounting commerce: %v", err)
	}
	defer costCommerce.Close()

	ic, err := costCommerce.CostAccounting().SetItemCost(SetItemCostInput{
		SKU:          "COST-SKU-1",
		CostMethod:   strPtrMQ("average"),
		StandardCost: strPtrMQ("10.00"),
		MaterialCost: strPtrMQ("6.00"),
		LaborCost:    strPtrMQ("2.50"),
		OverheadCost: strPtrMQ("1.50"),
		Currency:     strPtrMQ("USD"),
	})
	if err != nil || ic.StandardCost != "10.00" {
		t.Fatalf("SetItemCost failed: %+v (%v)", ic, err)
	}
	if got, err := costCommerce.CostAccounting().GetItemCost("COST-SKU-1"); err != nil || got == nil {
		t.Fatalf("GetItemCost failed: %v", err)
	}
	if list, err := costCommerce.CostAccounting().ListItemCosts(&ItemCostFilter{SKU: strPtrMQ("COST-SKU-1")}); err != nil || len(list) != 1 {
		t.Fatalf("ListItemCosts failed: %d (%v)", len(list), err)
	}
	if _, err := costCommerce.CostAccounting().UpdateAverageCost("COST-SKU-1", "10", "12.00"); err != nil {
		t.Fatalf("UpdateAverageCost: %v", err)
	}
	if _, err := costCommerce.CostAccounting().UpdateLastCost("COST-SKU-1", "12.50"); err != nil {
		t.Fatalf("UpdateLastCost: %v", err)
	}
	layer1, err := costCommerce.CostAccounting().CreateCostLayer(CreateCostLayerInput{
		SKU:        "COST-SKU-1",
		Quantity:   "10",
		UnitCost:   "10.00",
		SourceType: "purchase",
	})
	if err != nil {
		t.Fatalf("CreateCostLayer 1: %v", err)
	}
	if _, err := costCommerce.CostAccounting().CreateCostLayer(CreateCostLayerInput{
		SKU:        "COST-SKU-1",
		Quantity:   "10",
		UnitCost:   "14.00",
		SourceType: "purchase",
	}); err != nil {
		t.Fatalf("CreateCostLayer 2: %v", err)
	}
	if gotLayer, err := costCommerce.CostAccounting().GetCostLayer(layer1.ID); err != nil || gotLayer == nil {
		t.Fatalf("GetCostLayer failed: %v", err)
	}
	if layers, err := costCommerce.CostAccounting().ListCostLayers(&CostLayerFilter{SKU: strPtrMQ("COST-SKU-1")}); err != nil || len(layers) != 2 {
		t.Fatalf("ListCostLayers failed: %d (%v)", len(layers), err)
	}
	if fifoTxs, err := costCommerce.CostAccounting().IssueFIFO(IssueCostLayersInput{
		SKU:      "COST-SKU-1",
		Quantity: "4",
	}); err != nil || len(fifoTxs) < 1 {
		t.Fatalf("IssueFIFO failed: %d (%v)", len(fifoTxs), err)
	}
	if lifoTxs, err := costCommerce.CostAccounting().IssueLIFO(IssueCostLayersInput{
		SKU:      "COST-SKU-1",
		Quantity: "4",
	}); err != nil || len(lifoTxs) < 1 {
		t.Fatalf("IssueLIFO failed: %d (%v)", len(lifoTxs), err)
	}
	if rem, err := costCommerce.CostAccounting().GetLayersRemaining("COST-SKU-1"); err != nil || rem != "12" {
		t.Fatalf("GetLayersRemaining expected 12, got %q (%v)", rem, err)
	}
	if _, err := costCommerce.CostAccounting().RecordCostTransaction(RecordCostTransactionInput{
		SKU:             "COST-SKU-1",
		TransactionType: "receipt",
		Quantity:        "5",
		UnitCost:        "11.00",
		Notes:           strPtrMQ("Manual cost entry"),
	}); err != nil {
		t.Fatalf("RecordCostTransaction: %v", err)
	}
	if txs, err := costCommerce.CostAccounting().ListCostTransactions(&CostTransactionFilter{SKU: strPtrMQ("COST-SKU-1")}); err != nil || len(txs) < 1 {
		t.Fatalf("ListCostTransactions failed: %d (%v)", len(txs), err)
	}
	if _, err := costCommerce.CostAccounting().RecordVariance(RecordCostVarianceInput{
		SKU:          "COST-SKU-1",
		VarianceType: "purchase",
		StandardCost: "10.00",
		ActualCost:   "11.00",
		Quantity:     "5",
	}); err != nil {
		t.Fatalf("RecordVariance: %v", err)
	}
	if vars, err := costCommerce.CostAccounting().ListVariances(&CostVarianceFilter{SKU: strPtrMQ("COST-SKU-1")}); err != nil || len(vars) != 1 {
		t.Fatalf("ListVariances failed: %d (%v)", len(vars), err)
	}
	fromTS := time.Now().UTC().Add(-24 * time.Hour).Format(time.RFC3339)
	toTS := time.Now().UTC().Add(24 * time.Hour).Format(time.RFC3339)
	if _, err := costCommerce.CostAccounting().GetVarianceSummary(fromTS, toTS); err != nil {
		t.Fatalf("GetVarianceSummary: %v", err)
	}
	adj, err := costCommerce.CostAccounting().CreateAdjustment(CreateCostAdjustmentInput{
		SKU:            "COST-SKU-1",
		AdjustmentType: "standard_cost_update",
		NewCost:        "11.50",
		Reason:         "Annual standard revision",
		CreatedBy:      strPtrMQ("controller"),
	})
	if err != nil {
		t.Fatalf("CreateAdjustment: %v", err)
	}
	if gotAdj, err := costCommerce.CostAccounting().GetAdjustment(adj.ID); err != nil || gotAdj == nil {
		t.Fatalf("GetAdjustment failed: %v", err)
	}
	if adjs, err := costCommerce.CostAccounting().ListAdjustments(&CostAdjustmentFilter{SKU: strPtrMQ("COST-SKU-1")}); err != nil || len(adjs) != 1 {
		t.Fatalf("ListAdjustments failed: %d (%v)", len(adjs), err)
	}
	if _, err := costCommerce.CostAccounting().ApproveAdjustment(adj.ID, "cfo"); err != nil {
		t.Fatalf("ApproveAdjustment: %v", err)
	}
	if _, err := costCommerce.CostAccounting().ApplyAdjustment(adj.ID); err != nil {
		t.Fatalf("ApplyAdjustment: %v", err)
	}
	adj2, err := costCommerce.CostAccounting().CreateAdjustment(CreateCostAdjustmentInput{
		SKU:            "COST-SKU-1",
		AdjustmentType: "correction",
		NewCost:        "9.00",
		Reason:         "Duplicate",
	})
	if err != nil {
		t.Fatalf("create second adjustment: %v", err)
	}
	if _, err := costCommerce.CostAccounting().RejectAdjustment(adj2.ID); err != nil {
		t.Fatalf("RejectAdjustment: %v", err)
	}
	if _, err := costCommerce.CostAccounting().CalculateRollup("COST-SKU-1", nil); err != nil {
		t.Fatalf("CalculateRollup: %v", err)
	}
	if gotRollup, err := costCommerce.CostAccounting().GetRollup("COST-SKU-1"); err != nil || gotRollup == nil {
		t.Fatalf("GetRollup failed: %v", err)
	}
	if val, err := costCommerce.CostAccounting().GetInventoryValuation("average"); err != nil || val == nil {
		t.Fatalf("GetInventoryValuation failed: %v", err)
	}
	if _, err := costCommerce.CostAccounting().GetSKUCostSummary("COST-SKU-1"); err != nil {
		t.Fatalf("GetSKUCostSummary failed: %v", err)
	}
	if _, err := costCommerce.CostAccounting().GetTotalInventoryValue(); err != nil {
		t.Fatalf("GetTotalInventoryValue failed: %v", err)
	}
	today := time.Now().UTC().Format("2006-01-02")
	if cogs, err := costCommerce.CostAccounting().TransactionCOGS(today, today); err != nil || cogs == nil {
		t.Fatalf("TransactionCOGS failed: %v", err)
	}
	if books, err := costCommerce.CostAccounting().CloseBooksCheck(); err != nil || books == nil {
		t.Fatalf("CloseBooksCheck failed: %v", err)
	}
}
