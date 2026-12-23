// Reuse the field allowlist and exact decimal conversion from the repository command registry.
export function buildCatalogCommands({ fields, exactValue }) {
  function exchangeRate(p) {
    return {
      base_currency: p.baseCurrency.toUpperCase(),
      quote_currency: p.quoteCurrency.toUpperCase(),
      rate: exactValue(p.rate, 'rate'),
      source: p.source ?? 'manual',
    };
  }
  function fieldType(value) {
    const key = value.toLowerCase();
    const types = { int: 'integer', bool: 'boolean', number: 'decimal', datetime: 'date_time' };
    return Object.hasOwn(types, key) ? types[key] : key;
  }
  function customType(p) {
    return {
      ...fields(p, ['handle', 'displayName', 'description']),
      fields: p.fields?.map((a) => ({
        ...fields(a, ['key', 'description']),
        field_type: fieldType(a.fieldType),
        required: a.required ?? false,
        list: a.list ?? false,
      })),
    };
  }
  function customObject(p, create) {
    return {
      ...fields(p, ['typeHandle', 'handle', 'ownerType', 'ownerId']),
      values: p.valuesJson?.trim()
        ? JSON.parse(p.valuesJson)
        : (p.values ?? (create ? {} : undefined)),
    };
  }
  function condition(p) {
    return {
      ...fields(p, ['conditionType', 'operator', 'value']),
      is_required: p.isRequired ?? true,
    };
  }
  function promotionAmounts(p) {
    const result = {};
    for (const name of ['percentageOff', 'fixedAmountOff', 'maxDiscountAmount'])
      if (p[name] !== undefined && p[name] !== null)
        Object.assign(result, fields({ [name]: exactValue(p[name], name) }, [name]));
    return result;
  }
  function promotionDates(p) {
    const result = {};
    for (const name of ['startsAt', 'endsAt'])
      if (p[name] !== undefined && p[name] !== null)
        Object.assign(result, fields({ [name]: new Date(p[name]).toISOString() }, [name]));
    return result;
  }
  function promotionPatch(p) {
    const allowed = new Set([
      'name',
      'description',
      'internalNotes',
      'status',
      'percentageOff',
      'fixedAmountOff',
      'maxDiscountAmount',
      'startsAt',
      'endsAt',
      'totalUsageLimit',
      'perCustomerLimit',
      'priority',
    ]);
    for (const name of Object.keys(p))
      if (!allowed.has(name)) throw new Error(`Unsupported promotion update field '${name}'`);
    return {
      ...fields(p, [
        'name',
        'description',
        'internalNotes',
        'status',
        'totalUsageLimit',
        'perCustomerLimit',
        'priority',
      ]),
      ...promotionAmounts(p),
      ...promotionDates(p),
    };
  }
  return Object.freeze({
    create_warranty: {
      capability: 'warranties.create',
      entity: 'warranty',
      payload: (p) => ({
        ...fields(p, ['customerId', 'orderId', 'productId', 'serialNumber']),
        warranty_type: p.warrantyType ?? 'standard',
        duration_months: p.durationMonths ?? 12,
      }),
    },
    create_warranty_claim: {
      capability: 'warranties.claim.create',
      entity: 'claim',
      payload: (p) => ({
        ...fields(p, ['warrantyId', 'contactEmail', 'contactPhone']),
        issue_description: p.issueDescription ?? p.description,
      }),
    },
    approve_warranty_claim: {
      capability: 'warranties.claim.approve',
      entity: 'claim',
      payload: (p) => fields(p, ['claimId']),
    },
    deny_warranty_claim: {
      capability: 'warranties.claim.deny',
      entity: 'claim',
      payload: (p) => fields(p, ['claimId', 'reason']),
    },
    complete_warranty_claim: {
      capability: 'warranties.claim.complete',
      entity: 'claim',
      payload: (p) => fields(p, ['claimId', 'resolution']),
    },
    update_warranty: {
      capability: 'warranties.update',
      entity: 'warranty',
      payload: (p) =>
        fields(p, [
          'warrantyId',
          'status',
          'serialNumber',
          'endDate',
          'coverageDescription',
          'terms',
          'notes',
        ]),
    },
    void_warranty: {
      capability: 'warranties.void',
      entity: 'warranty',
      payload: (p) => fields(p, ['warrantyId']),
    },
    expire_warranty: {
      capability: 'warranties.expire',
      entity: 'warranty',
      payload: (p) => fields(p, ['warrantyId']),
    },
    transfer_warranty: {
      capability: 'warranties.transfer',
      entity: 'warranty',
      payload: (p) => fields(p, ['warrantyId', 'newCustomerId']),
    },
    update_warranty_claim: {
      capability: 'warranties.claim.update',
      entity: 'claim',
      payload: (p) =>
        fields(p, [
          'claimId',
          'status',
          'resolution',
          'repairCost',
          'replacementProductId',
          'refundAmount',
          'denialReason',
          'internalNotes',
          'customerNotes',
        ]),
    },
    cancel_warranty_claim: {
      capability: 'warranties.claim.cancel',
      entity: 'claim',
      payload: (p) => fields(p, ['claimId']),
    },
    create_credit_account: {
      capability: 'credit.account.create',
      entity: 'creditAccount',
      payload: (p) => fields(p, ['customerId', 'creditLimit', 'paymentTerms', 'notes']),
    },
    adjust_credit_limit: {
      capability: 'credit.account.adjust_limit',
      entity: 'creditAccount',
      payload: (p) => fields(p, ['customerId', 'newLimit', 'reason']),
    },
    suspend_credit_account: {
      capability: 'credit.account.suspend',
      entity: 'creditAccount',
      payload: (p) => fields(p, ['customerId', 'reason']),
    },
    reactivate_credit_account: {
      capability: 'credit.account.reactivate',
      entity: 'creditAccount',
      payload: (p) => fields(p, ['customerId']),
    },
    update_credit_account: {
      capability: 'credit.account.update',
      entity: 'creditAccount',
      payload: (p) =>
        fields(p, [
          'creditAccountId',
          'creditLimit',
          'status',
          'paymentTerms',
          'riskRating',
          'notes',
        ]),
    },
    reserve_credit: {
      capability: 'credit.reservation.reserve',
      entity: 'creditAccount',
      payload: (p) => fields(p, ['customerId', 'orderId', 'amount']),
    },
    release_credit_reservation: {
      capability: 'credit.reservation.release',
      entity: 'creditAccount',
      payload: (p) => fields(p, ['customerId', 'orderId']),
    },
    charge_credit: {
      capability: 'credit.charge',
      entity: 'creditAccount',
      payload: (p) => fields(p, ['customerId', 'orderId', 'amount']),
    },
    apply_credit_payment: {
      capability: 'credit.payment.apply',
      entity: 'creditAccount',
      payload: (p) => fields(p, ['customerId', 'amount', 'referenceId']),
    },
    place_credit_hold: {
      capability: 'credit.hold.place',
      entity: 'hold',
      payload: (p) => fields(p, ['customerId', 'orderId', 'holdType', 'holdAmount', 'reason']),
    },
    release_credit_hold: {
      capability: 'credit.hold.release',
      entity: 'hold',
      payload: (p) => fields(p, ['holdId', 'releaseNotes']),
    },
    submit_credit_application: {
      capability: 'credit.application.submit',
      entity: 'application',
      payload: (p) =>
        fields(p, [
          'customerId',
          'requestedLimit',
          'businessName',
          'taxId',
          'yearsInBusiness',
          'annualRevenue',
          'bankReference',
          'tradeReferences',
        ]),
    },
    review_credit_application: {
      capability: 'credit.application.review',
      entity: 'application',
      payload: (p) => fields(p, ['applicationId', 'approvedLimit', 'status', 'decisionNotes']),
    },
    withdraw_credit_application: {
      capability: 'credit.application.withdraw',
      entity: 'application',
      payload: (p) => fields(p, ['applicationId']),
    },
    record_credit_transaction: {
      capability: 'credit.transaction.record',
      entity: 'transaction',
      payload: (p) =>
        fields(p, [
          'customerId',
          'transactionType',
          'amount',
          'referenceType',
          'referenceId',
          'notes',
        ]),
    },
    set_item_cost: {
      capability: 'costs.item.set',
      entity: 'itemCost',
      payload: (p) =>
        fields(p, [
          'sku',
          'costMethod',
          'standardCost',
          'materialCost',
          'laborCost',
          'overheadCost',
        ]),
    },
    update_average_item_cost: {
      capability: 'costs.item.average',
      entity: 'itemCost',
      payload: (p) => fields(p, ['sku', 'quantity', 'unitCost']),
    },
    create_cost_layer: {
      capability: 'costs.layer.create',
      entity: 'layer',
      payload: (p) => ({
        ...fields(p, ['sku', 'quantity', 'unitCost', 'sourceId', 'lotId', 'locationId']),
        source_type: p.sourceType ?? 'purchase',
      }),
    },
    record_cost_variance: {
      capability: 'costs.variance.record',
      entity: 'variance',
      payload: (p) =>
        fields(p, [
          'sku',
          'varianceType',
          'standardCost',
          'actualCost',
          'quantity',
          'referenceType',
          'referenceId',
          'notes',
        ]),
    },
    create_cost_adjustment: {
      capability: 'costs.adjustment.create',
      entity: 'adjustment',
      payload: (p) => fields(p, ['sku', 'adjustmentType', 'newCost', 'reason']),
    },
    approve_cost_adjustment: {
      capability: 'costs.adjustment.approve',
      entity: 'adjustment',
      payload: (p) => fields(p, ['adjustmentId']),
    },
    apply_cost_adjustment: {
      capability: 'costs.adjustment.apply',
      entity: 'adjustment',
      payload: (p) => fields(p, ['adjustmentId']),
    },
    reject_cost_adjustment: {
      capability: 'costs.adjustment.reject',
      entity: 'adjustment',
      payload: (p) => fields(p, ['adjustmentId']),
    },
    calculate_cost_rollup: {
      capability: 'costs.rollup.calculate',
      entity: 'rollup',
      payload: (p) => fields(p, ['sku', 'bomId']),
    },
    set_exchange_rate: {
      capability: 'currency.rate.set',
      entity: 'rate',
      payload: (p) => exchangeRate(p),
    },
    set_exchange_rates: {
      capability: 'currency.rate.set_many',
      entity: 'rates',
      payload: (p) => ({ rates: p.rates.map(exchangeRate) }),
    },
    delete_exchange_rate: {
      capability: 'currency.rate.delete',
      payload: (p) => fields(p, ['rateId']),
    },
    update_currency_settings: {
      capability: 'currency.settings.update',
      entity: 'settings',
      payload: (p) => ({
        ...fields(p, ['autoConvert', 'roundingMode']),
        base_currency: p.baseCurrency?.toUpperCase(),
        enabled_currencies: p.enabledCurrencies?.map((c) => c.toUpperCase()),
      }),
    },
    set_base_currency: {
      capability: 'currency.settings.base',
      entity: 'settings',
      payload: (p) => ({ currency: p.currency.toUpperCase() }),
    },
    enable_currencies: {
      capability: 'currency.settings.enable',
      entity: 'settings',
      payload: (p) => ({ currencies: p.currencies.map((c) => c.toUpperCase()) }),
    },
    create_tax_jurisdiction: {
      capability: 'tax.jurisdiction.create',
      entity: 'jurisdiction',
      payload: (p) => ({
        ...fields(p, ['code', 'name', 'countryCode', 'stateCode']),
        level: p.level.toLowerCase(),
        postal_codes: [],
      }),
    },
    create_tax_rate: {
      capability: 'tax.rate.create',
      entity: 'rate',
      payload: (p) => ({
        ...fields(p, ['jurisdictionId', 'name', 'isCompound', 'effectiveFrom', 'effectiveTo']),
        tax_type: p.taxType.toLowerCase(),
        product_category: p.productCategory?.toLowerCase(),
        rate: exactValue(p.rate, 'rate'),
      }),
    },
    create_tax_exemption: {
      capability: 'tax.exemption.create',
      entity: 'exemption',
      payload: (p) => ({
        ...fields(p, ['customerId', 'certificateNumber', 'issuingAuthority', 'expiresAt']),
        exemption_type: p.exemptionType.toLowerCase(),
      }),
    },
    update_tax_settings: {
      capability: 'tax.settings.update',
      entity: 'settings',
      payload: (p) =>
        fields(p, [
          'enabled',
          'calculationMethod',
          'compoundMethod',
          'taxShipping',
          'taxHandling',
          'defaultProductCategory',
          'roundingMode',
          'decimalPlaces',
          'taxProvider',
        ]),
    },
    set_tax_enabled: {
      capability: 'tax.settings.enable',
      entity: 'settings',
      payload: (p) => fields(p, ['enabled']),
    },
    create_custom_object_type: {
      capability: 'custom_objects.type.create',
      entity: 'type',
      payload: (p) => customType(p),
    },
    update_custom_object_type: {
      capability: 'custom_objects.type.update',
      entity: 'type',
      payload: (p) => ({ id: p.id, changes: customType(p) }),
    },
    delete_custom_object_type: {
      capability: 'custom_objects.type.delete',
      payload: (p) => fields(p, ['id']),
    },
    create_custom_object: {
      capability: 'custom_objects.record.create',
      entity: 'object',
      payload: (p) => customObject(p, true),
    },
    update_custom_object: {
      capability: 'custom_objects.record.update',
      entity: 'object',
      payload: (p) => ({ id: p.id, changes: customObject(p, false) }),
    },
    delete_custom_object: {
      capability: 'custom_objects.record.delete',
      payload: (p) => fields(p, ['id']),
    },
    revoke_print_station: {
      capability: 'print.station.revoke',
      entity: 'station',
      payload: (p) => ({ station_id: p.id }),
    },
    enqueue_print_job: {
      capability: 'print.job.enqueue',
      entity: 'job',
      payload: (p) => ({
        station_id: p.stationId,
        job: { ...fields(p, ['payload', 'printerName']), payload_kind: p.payloadKind ?? 'zpl' },
      }),
    },
    pick_up_next_print_job: {
      capability: 'print.job.pick_up',
      entity: 'job',
      payload: (p) => fields(p, ['stationId']),
    },
    complete_print_job: {
      capability: 'print.job.complete',
      entity: 'job',
      payload: (p) => fields(p, ['jobId', 'success']),
    },
    create_bom: {
      capability: 'manufacturing.bom.create',
      entity: 'bom',
      payload: (p) => fields(p, ['name', 'productId', 'description', 'revision']),
    },
    add_bom_component: {
      capability: 'manufacturing.bom.component.add',
      entity: 'component',
      payload: (p) => ({
        bom_id: p.bomId,
        component: {
          ...fields(p, ['name']),
          component_sku: p.sku,
          quantity: exactValue(p.quantity, 'quantity'),
          unit_of_measure: p.unitOfMeasure ?? 'each',
        },
      }),
    },
    activate_bom: {
      capability: 'manufacturing.bom.activate',
      entity: 'bom',
      payload: (p) => fields(p, ['bomId']),
    },
    update_bom: {
      capability: 'manufacturing.bom.update',
      entity: 'bom',
      payload: (p) => fields(p, ['bomId', 'name', 'description', 'revision', 'status']),
    },
    update_bom_component: {
      capability: 'manufacturing.bom.component.update',
      entity: 'component',
      payload: (p) => ({
        component_id: p.componentId,
        component: {
          ...fields(p, ['name']),
          component_sku: p.sku,
          quantity: exactValue(p.quantity, 'quantity'),
          unit_of_measure: p.unitOfMeasure ?? 'each',
        },
      }),
    },
    remove_bom_component: {
      capability: 'manufacturing.bom.component.remove',
      payload: (p) => fields(p, ['componentId']),
    },
    create_work_order: {
      capability: 'manufacturing.work_order.create',
      entity: 'workOrder',
      payload: (p) => ({
        ...fields(p, ['productId', 'bomId', 'priority', 'notes', 'scheduledStart', 'scheduledEnd']),
        stock: fields(p.stock, ['sourceLocationId', 'outputLocationId', 'outputSku']),
        quantity_to_build: exactValue(p.quantityToBuild, 'quantityToBuild'),
      }),
    },
    configure_work_order_stock: {
      capability: 'manufacturing.work_order.route',
      entity: 'workOrder',
      payload: (p) => ({
        id: p.workOrderId,
        stock: fields(p.stock, ['sourceLocationId', 'outputLocationId', 'outputSku']),
      }),
    },
    start_work_order: {
      capability: 'manufacturing.work_order.start',
      entity: 'workOrder',
      payload: (p) => ({ id: p.workOrderId }),
    },
    complete_work_order: {
      capability: 'manufacturing.work_order.complete',
      entity: 'workOrder',
      payload: (p) => ({
        id: p.workOrderId,
        quantity: exactValue(p.quantityCompleted, 'quantityCompleted'),
      }),
    },
    cancel_work_order: {
      capability: 'manufacturing.work_order.cancel',
      entity: 'workOrder',
      payload: (p) => ({ id: p.workOrderId }),
    },
    hold_work_order: {
      capability: 'manufacturing.work_order.hold',
      entity: 'workOrder',
      payload: (p) => ({ id: p.workOrderId }),
    },
    resume_work_order: {
      capability: 'manufacturing.work_order.resume',
      entity: 'workOrder',
      payload: (p) => ({ id: p.workOrderId }),
    },
    add_work_order_task: {
      capability: 'manufacturing.work_order.task.add',
      entity: 'task',
      payload: (p) => ({
        work_order_id: p.workOrderId,
        task: fields(p, ['sequence', 'taskName', 'estimatedHours', 'assignedTo', 'notes']),
      }),
    },
    update_work_order_task: {
      capability: 'manufacturing.work_order.task.update',
      entity: 'task',
      payload: (p) => ({
        task_id: p.taskId,
        changes: fields(p, [
          'sequence',
          'taskName',
          'status',
          'estimatedHours',
          'actualHours',
          'assignedTo',
          'startedAt',
          'completedAt',
          'notes',
        ]),
      }),
    },
    remove_work_order_task: {
      capability: 'manufacturing.work_order.task.remove',
      payload: (p) => fields(p, ['taskId']),
    },
    start_work_order_task: {
      capability: 'manufacturing.work_order.task.start',
      entity: 'task',
      payload: (p) => fields(p, ['taskId']),
    },
    complete_work_order_task: {
      capability: 'manufacturing.work_order.task.complete',
      entity: 'task',
      payload: (p) => fields(p, ['taskId', 'actualHours']),
    },
    add_work_order_material: {
      capability: 'manufacturing.work_order.material.add',
      entity: 'material',
      payload: (p) => ({
        work_order_id: p.workOrderId,
        material: fields(p, ['componentId', 'componentSku', 'componentName', 'quantity']),
      }),
    },
    consume_work_order_material: {
      capability: 'manufacturing.work_order.material.consume',
      entity: 'material',
      payload: (p) => fields(p, ['materialId', 'quantity']),
    },
    create_promotion: {
      capability: 'promotions.create',
      entity: 'promotion',
      payload: (p) => ({
        ...fields(p, ['name', 'description', 'applicableSkus']),
        ...promotionAmounts(p),
        ...promotionDates(p),
        promotion_type: p.type,
        trigger: p.trigger ?? 'automatic',
        target: 'order',
        stacking: 'stackable',
        priority: 1,
        conditions: p.conditions?.map(condition),
      }),
    },
    update_promotion: {
      capability: 'promotions.update',
      entity: 'promotion',
      variant: {
        capability: 'promotions.update_status',
        matches: (p) => p?.updates?.status !== undefined && p.updates.status !== null,
      },
      payload: (p) => ({ promotion_id: p.promotionId, changes: promotionPatch(p.updates) }),
    },
    activate_promotion: {
      capability: 'promotions.activate',
      entity: 'promotion',
      payload: (p) => fields(p, ['promotionId']),
    },
    deactivate_promotion: {
      capability: 'promotions.deactivate',
      entity: 'promotion',
      payload: (p) => fields(p, ['promotionId']),
    },
    delete_promotion: {
      capability: 'promotions.delete',
      payload: (p) => fields(p, ['promotionId']),
    },
    add_promotion_condition: {
      capability: 'promotions.condition.add',
      entity: 'promotion',
      payload: (p) => ({ promotion_id: p.promotionId, condition: condition(p.condition) }),
    },
    create_coupon: {
      capability: 'promotions.coupon.create',
      entity: 'coupon',
      payload: (p) => ({
        ...fields(p, ['promotionId', 'usageLimit', 'perCustomerLimit']),
        ...promotionDates(p),
        code: p.code.toUpperCase(),
      }),
    },
    record_promotion_usage: {
      capability: 'promotions.usage.record',
      entity: 'usage',
      payload: (p) => ({
        ...fields(p, ['promotionId', 'couponId', 'customerId', 'orderId', 'cartId']),
        currency: p.currency.toUpperCase(),
        discount_amount: exactValue(p.discountAmount, 'discountAmount'),
      }),
    },
    apply_cart_promotions: {
      capability: 'promotions.cart.apply',
      entity: 'evaluation',
      payload: (p) => ({ cart_id: p.cartId }),
    },
    pair_print_station: {
      capability: 'print.station.pair',
      entity: 'station',
      payload: (p) => ({ name: p.name, printers: p.printers ?? [] }),
    },
    convert_wishlist_to_cart: {
      capability: 'wishlists.convert',
      entity: 'conversion',
      variant: {
        capability: 'wishlists.convert_and_clear',
        matches: (p) => p?.clearWishlist === true,
      },
      payload: (p) => ({ wishlist_id: p.wishlistId, clear_wishlist: p.clearWishlist ?? false }),
    },
    close_month: {
      capability: 'ledger.month.close',
      entity: 'report',
      payload: (p) => ({
        period_id: p.periodId,
        dry_run: p.dryRun ?? false,
        skip_depreciation: p.skipDepreciation ?? false,
        skip_revenue_recognition: p.skipRevenueRecognition ?? false,
        skip_fx_revaluation: p.skipFxRevaluation ?? false,
        skip_period_close: p.skipPeriodClose ?? false,
        fail_on_warnings: p.failOnWarnings ?? false,
      }),
    },
  });
}
