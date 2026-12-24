import { buildCatalogCommands } from './kernel-catalog-commands.js';
import { toEngineRules } from './tools/segments.js';
import { parsePurchaseLines } from './tools/suppliers.js';
import { parseInvoiceItems } from './tools/invoices.js';

// Wire adapters for typed repository commands. Fields are selected explicitly so
// tool options and caller-supplied identity cannot enter a domain payload.
function fields(params, names) {
  const result = {};
  for (const name of names) {
    if (params[name] !== undefined) {
      result[name.replace(/[A-Z]/g, (letter) => '_' + letter.toLowerCase())] = params[name];
    }
  }
  return result;
}

function isPresent(value) {
  return value !== undefined && value !== null;
}

function exactAmount(value, key) {
  if (typeof value !== 'string' || !/^-?\d+(?:\.\d+)?$/.test(value)) {
    throw new Error(`Governed commands require ${key} as an exact decimal string.`);
  }
  return value;
}

function exactValue(value, key) {
  if (Number.isSafeInteger(value)) return String(value);
  return exactAmount(value, key);
}

function exactQuantity(value) {
  if (typeof value === 'number' && Number.isSafeInteger(value)) return String(value);
  return exactAmount(value, 'quantity');
}

function normalizeEnum(value, aliases) {
  const key = value.toLowerCase();
  return Object.hasOwn(aliases, key) ? aliases[key] : key;
}

function planUpdates(updates) {
  const allowed = [
    'name',
    'description',
    'price',
    'setupFee',
    'trialDays',
    'trialRequiresPaymentMethod',
    'minCycles',
    'maxCycles',
    'discountPercent',
    'discountAmount',
  ];
  for (const key of Object.keys(updates)) {
    if (!allowed.includes(key)) throw new Error(`Unsupported plan update field '${key}'.`);
  }
  for (const key of ['price', 'setupFee', 'discountPercent', 'discountAmount']) {
    if (isPresent(updates[key])) exactAmount(updates[key], key);
  }
  return fields(updates, allowed);
}

function segmentRules(params) {
  if (params.conditions === undefined) {
    if (params.conditionLogic !== undefined)
      throw new Error('Changing conditionLogic requires conditions.');
    return undefined;
  }
  const { rules, error } = toEngineRules(params.conditions, params.conditionLogic);
  if (error) throw new Error(error);
  return rules;
}

function searchConfigFields(p, creating) {
  const list = (values, convert) => values?.map(convert) ?? (creating ? [] : undefined);
  return {
    ...fields(p, ['name', 'description', 'isActive']),
    searchable_fields: list(p.searchableFields, (f) => ({
      ...fields(f, ['fieldName', 'weight']),
      tokenizer: f.tokenizer ?? 'standard',
      enabled: f.enabled ?? true,
    })),
    facets: list(p.facets, (f) => ({
      ...fields(f, ['fieldName', 'displayName', 'maxValues']),
      facet_type: f.facetType ?? 'value',
      sort_order: f.sortOrder ?? 0,
    })),
    synonyms: list(p.synonyms, (s) => fields(s, ['canonical', 'synonyms'])),
    boost_rules: list(p.boostRules, (b) => fields(b, ['field', 'valueMatch', 'boostFactor'])),
  };
}

export const repositoryCommands = Object.freeze({
  ...buildCatalogCommands({ fields, exactValue }),
  adjust_inventory: {
    capability: 'inventory.adjust',
    payload: ({ sku, quantity, reason }) => {
      return { sku, quantity: exactQuantity(quantity), reason };
    },
  },
  create_backorder: {
    capability: 'backorders.create',
    entity: 'backorder',
    payload: (params) => ({
      ...fields(params, ['orderId', 'customerId', 'sku', 'notes']),
      priority: params.priority?.toLowerCase(),
      quantity: exactQuantity(params.quantity),
    }),
  },
  update_backorder: {
    capability: 'backorders.update',
    entity: 'backorder',
    payload: (params) => ({
      backorder_id: params.backorderId,
      changes: {
        ...fields(params, ['expectedDate', 'promisedDate', 'sourceLocationId', 'notes']),
        priority: params.priority?.toLowerCase(),
      },
    }),
  },
  cancel_backorder: {
    capability: 'backorders.cancel',
    entity: 'backorder',
    payload: (params) => fields(params, ['backorderId']),
  },
  allocate_backorder: {
    capability: 'backorders.allocate',
    entity: 'allocation',
    payload: (params) => ({
      ...fields(params, ['backorderId', 'locationId', 'lotId', 'expiresAt']),
      quantity: exactQuantity(params.quantity),
    }),
  },
  fulfill_backorder: {
    capability: 'backorders.fulfill',
    entity: 'backorder',
    payload: (params) => ({
      ...fields(params, ['backorderId', 'sourceType', 'sourceId', 'notes']),
      quantity: exactQuantity(params.quantity),
    }),
  },
  confirm_backorder_allocation: {
    capability: 'backorders.allocation.confirm',
    entity: 'allocation',
    payload: (params) => fields(params, ['allocationId']),
  },
  release_backorder_allocation: {
    capability: 'backorders.allocation.release',
    entity: 'allocation',
    payload: (params) => fields(params, ['allocationId']),
  },
  expire_backorder_allocations: {
    capability: 'backorders.allocation.expire',
    entity: 'expired',
    payload: () => ({}),
  },
  auto_allocate_inventory: {
    capability: 'backorders.allocate_available',
    entity: 'allocations',
    payload: (params) => fields(params, ['sku']),
  },
  enroll_paid_membership: {
    capability: 'subscriptions.membership.enroll',
    entity: 'subscription',
    payload: (params) => fields(params, ['paymentId', 'planId']),
  },
  record_paid_renewal: {
    capability: 'subscriptions.membership.renew',
    entity: 'billingCycle',
    payload: (params) => ({
      ...fields(params, ['subscriptionId', 'paymentId', 'invoiceKey', 'periodStart', 'periodEnd']),
      tax: exactAmount(params.tax ?? '0', 'tax'),
    }),
  },
  create_subscription: {
    capability: 'subscriptions.enroll',
    entity: 'subscription',
    payload: (params) =>
      fields(params, ['customerId', 'planId', 'paymentMethodId', 'skipTrial', 'couponCode']),
  },
  pause_subscription: {
    capability: 'subscriptions.pause',
    entity: 'subscription',
    payload: ({ subscriptionId, resumeAt, reason }) => ({
      subscription_id: subscriptionId,
      changes: {
        resume_at: !isPresent(resumeAt) ? null : new Date(resumeAt).toISOString(),
        reason,
      },
    }),
  },
  resume_subscription: {
    capability: 'subscriptions.resume',
    entity: 'subscription',
    payload: (params) => fields(params, ['subscriptionId']),
  },
  cancel_subscription: {
    capability: 'subscriptions.cancel',
    entity: 'subscription',
    payload: (params) => ({
      subscription_id: params.subscriptionId,
      changes: fields(params, ['immediate', 'reason']),
    }),
  },
  skip_billing_cycle: {
    capability: 'subscriptions.cycle.skip',
    entity: 'subscription',
    payload: (params) => ({
      subscription_id: params.subscriptionId,
      changes: fields(params, ['reason']),
    }),
  },
  mark_billing_cycle_paid: {
    capability: 'subscriptions.cycle.mark_paid',
    entity: 'billingCycle',
    payload: (params) => fields(params, ['cycleId']),
  },
  update_subscription: {
    capability: 'subscriptions.update',
    variant: {
      capability: 'subscriptions.update_status',
      matches: (params) => isPresent(params?.updates?.status),
    },
    entity: 'subscription',
    payload: ({ subscriptionId, updates }) => {
      const allowed = [
        'status',
        'price',
        'paymentMethodId',
        'nextBillingDate',
        'discountPercent',
        'discountAmount',
        'couponCode',
      ];
      for (const key of Object.keys(updates)) {
        if (!allowed.includes(key))
          throw new Error(`Unsupported subscription update field '${key}'.`);
      }
      for (const key of ['price', 'discountPercent', 'discountAmount']) {
        if (isPresent(updates[key])) exactAmount(updates[key], key);
      }
      const changes = fields(updates, allowed);
      if (isPresent(changes.next_billing_date))
        changes.next_billing_date = new Date(changes.next_billing_date).toISOString();
      return { subscription_id: subscriptionId, changes };
    },
  },
  create_subscription_plan: {
    capability: 'subscriptions.plan.create',
    entity: 'plan',
    payload: (params) => ({
      ...fields(params, ['name', 'billingInterval', 'description', 'trialDays']),
      currency: params.currency?.toUpperCase() ?? null,
      price: exactAmount(params.price, 'price'),
      setup_fee: !isPresent(params.setupFee) ? null : exactAmount(params.setupFee, 'setupFee'),
    }),
  },
  update_subscription_plan: {
    capability: 'subscriptions.plan.update',
    entity: 'plan',
    payload: ({ planId, updates }) => ({ plan_id: planId, updates: planUpdates(updates) }),
  },
  activate_subscription_plan: {
    capability: 'subscriptions.plan.activate',
    entity: 'plan',
    payload: (params) => fields(params, ['planId']),
  },
  archive_subscription_plan: {
    capability: 'subscriptions.plan.archive',
    entity: 'plan',
    payload: (params) => fields(params, ['planId']),
  },
  start_receiving: {
    capability: 'receiving.receipt.start',
    payload: (params) => fields(params, ['receiptId']),
  },
  cancel_receipt: {
    capability: 'receiving.receipt.cancel',
    payload: (params) => fields(params, ['receiptId']),
  },
  assign_put_away: {
    capability: 'receiving.put_away.assign',
    entity: 'putAway',
    payload: (params) => fields(params, ['putAwayId', 'assignedTo']),
  },
  create_fulfillment_wave: {
    capability: 'fulfillment.wave.create',
    entity: 'wave',
    payload: (params) => fields(params, ['warehouseId', 'orderIds', 'priority', 'notes']),
  },
  cancel_fulfillment_wave: {
    capability: 'fulfillment.wave.cancel',
    entity: 'wave',
    payload: (params) => fields(params, ['waveId']),
  },
  release_fulfillment_wave: {
    capability: 'fulfillment.wave.release',
    entity: 'wave',
    payload: (params) => fields(params, ['waveId']),
  },
  complete_fulfillment_wave: {
    capability: 'fulfillment.wave.complete',
    entity: 'wave',
    payload: (params) => fields(params, ['waveId']),
  },
  assign_pick_task: {
    capability: 'fulfillment.pick.assign',
    entity: 'pick',
    payload: (params) => fields(params, ['pickId', 'assignedTo']),
  },
  start_pick_task: {
    capability: 'fulfillment.pick.start',
    entity: 'pick',
    payload: (params) => fields(params, ['pickId']),
  },
  cancel_pick_task: {
    capability: 'fulfillment.pick.cancel',
    entity: 'pick',
    payload: (params) => fields(params, ['pickId']),
  },
  create_pick_task: {
    capability: 'fulfillment.pick.create',
    entity: 'pick',
    payload: (params) => ({
      ...fields(params, [
        'waveId',
        'orderId',
        'orderItemId',
        'warehouseId',
        'sku',
        'productName',
        'sourceLocationId',
        'lotId',
        'serialNumber',
        'priority',
        'notes',
      ]),
      quantity_requested: exactAmount(params.quantityRequested, 'quantityRequested'),
    }),
  },
  create_picks_for_order: {
    capability: 'fulfillment.pick.create_for_order',
    entity: 'picks',
    payload: (params) => fields(params, ['orderId', 'warehouseId']),
  },
  complete_pick_task: {
    capability: 'fulfillment.pick.complete',
    entity: 'pick',
    payload: (params) => ({
      ...fields(params, ['pickId', 'shortReason', 'lotId', 'serialNumber']),
      quantity_picked: exactAmount(params.quantityPicked, 'quantityPicked'),
      quantity_short: isPresent(params.quantityShort)
        ? exactAmount(params.quantityShort, 'quantityShort')
        : undefined,
    }),
  },
  report_pick_short: {
    capability: 'fulfillment.pick.report_short',
    entity: 'pick',
    payload: (params) => ({
      ...fields(params, ['pickId', 'reason']),
      short_quantity: exactAmount(params.shortQuantity, 'shortQuantity'),
    }),
  },
  create_pack_task: {
    capability: 'fulfillment.pack.create',
    entity: 'pack',
    payload: (params) => fields(params, ['orderId', 'notes']),
  },
  assign_pack_task: {
    capability: 'fulfillment.pack.assign',
    entity: 'pack',
    payload: (params) => fields(params, ['packTaskId', 'assignedTo']),
  },
  start_pack_task: {
    capability: 'fulfillment.pack.start',
    entity: 'pack',
    payload: (params) => fields(params, ['packTaskId']),
  },
  complete_pack_task: {
    capability: 'fulfillment.pack.complete',
    entity: 'pack',
    payload: (params) => fields(params, ['packTaskId']),
  },
  cancel_pack_task: {
    capability: 'fulfillment.pack.cancel',
    entity: 'pack',
    payload: (params) => fields(params, ['packTaskId']),
  },
  add_pack_carton: {
    capability: 'fulfillment.carton.add',
    entity: 'carton',
    payload: (params) => ({
      ...fields(params, ['packTaskId', 'packageType']),
      weight_kg: isPresent(params.weightKg) ? exactAmount(params.weightKg, 'weightKg') : undefined,
      length_cm: isPresent(params.lengthCm) ? exactAmount(params.lengthCm, 'lengthCm') : undefined,
      width_cm: isPresent(params.widthCm) ? exactAmount(params.widthCm, 'widthCm') : undefined,
      height_cm: isPresent(params.heightCm) ? exactAmount(params.heightCm, 'heightCm') : undefined,
    }),
  },
  add_carton_item: {
    capability: 'fulfillment.carton.item.add',
    entity: 'item',
    payload: (params) => ({
      ...fields(params, ['cartonId', 'sku', 'lotId', 'serialNumber']),
      quantity: exactAmount(params.quantity, 'quantity'),
    }),
  },
  mark_carton_label_printed: {
    capability: 'fulfillment.carton.mark_label_printed',
    entity: 'carton',
    payload: (params) => fields(params, ['cartonId']),
  },
  create_ship_task: {
    capability: 'fulfillment.ship.create',
    entity: 'ship',
    payload: (params) =>
      fields(params, ['orderId', 'shipmentId', 'packTaskId', 'carrier', 'serviceLevel', 'notes']),
  },
  assign_ship_task: {
    capability: 'fulfillment.ship.assign',
    entity: 'ship',
    payload: (params) => fields(params, ['shipTaskId', 'assignedTo']),
  },
  print_ship_task_label: {
    capability: 'fulfillment.ship.print_label',
    entity: 'ship',
    payload: (params) => fields(params, ['shipTaskId', 'labelUrl']),
  },
  complete_ship_task: {
    capability: 'fulfillment.ship.complete',
    entity: 'ship',
    payload: (params) => ({
      ...fields(params, ['shipTaskId', 'trackingNumber']),
      shipping_cost: isPresent(params.shippingCost)
        ? exactAmount(params.shippingCost, 'shippingCost')
        : undefined,
    }),
  },
  cancel_ship_task: {
    capability: 'fulfillment.ship.cancel',
    entity: 'ship',
    payload: (params) => fields(params, ['shipTaskId']),
  },
  fulfill_order_stock: {
    capability: 'inventory.order.fulfill',
    entity: 'orderId',
    payload: (params) => fields(params, ['orderId']),
  },
  mark_failed_payment: {
    capability: 'payments.fail',
    entity: 'payment',
    payload: (params) => fields(params, ['paymentId', 'reason', 'code']),
  },
  cancel_payment: {
    capability: 'payments.cancel',
    entity: 'payment',
    payload: (params) => fields(params, ['paymentId']),
  },
  cancel_order: {
    capability: 'orders.transition',
    entity: 'order',
    payload: ({ orderId }) => ({ order_id: orderId, status: 'cancelled', payment_status: null }),
  },
  create_fixed_asset: {
    capability: 'assets.create',
    entity: 'asset',
    payload: (p) => ({
      ...fields(p, [
        'name',
        'description',
        'category',
        'acquisitionDate',
        'acquisitionCost',
        'usefulLifeMonths',
        'inServiceDate',
        'assetAccountId',
        'accumulatedDepreciationAccountId',
        'acquisitionOffsetAccountId',
        'disposalGainLossAccountId',
        'depreciationExpenseAccountId',
        'currency',
      ]),
      salvage_value: p.salvageValue ?? '0',
      depreciation_method: {
        method: p.depreciationMethod,
        ...(p.depreciationMethod === 'declining_balance' ? { rate: p.decliningBalanceRate } : {}),
      },
    }),
  },
  place_asset_in_service: {
    capability: 'assets.place_in_service',
    entity: 'asset',
    payload: (p) => fields(p, ['assetId', 'inServiceDate']),
  },
  dispose_fixed_asset: {
    capability: 'assets.dispose',
    entity: 'asset',
    payload: (p) => fields(p, ['assetId', 'disposalProceeds', 'disposalDate', 'notes']),
  },
  write_off_fixed_asset: {
    capability: 'assets.write_off',
    entity: 'asset',
    payload: (p) => fields(p, ['assetId', 'reason']),
  },
  generate_depreciation_schedule: {
    capability: 'assets.schedule.generate',
    entity: 'schedule',
    payload: (p) => fields(p, ['assetId']),
  },
  post_depreciation: {
    capability: 'assets.depreciation.post',
    payload: (p) => ({ asset_id: p.assetId, periods: p.periods ?? 1 }),
  },
  create_revenue_contract: {
    capability: 'revenue.contract.create',
    entity: 'contract',
    payload: (p) => ({
      ...fields(p, [
        'customerId',
        'transactionPrice',
        'effectiveDate',
        'currency',
        'contractNumber',
        'orderId',
        'invoiceId',
      ]),
      obligations: p.obligations.map((ob) => ({
        ...fields(ob, ['description', 'allocatedAmount', 'standaloneSellingPrice']),
        recognition_method: {
          method: ob.recognitionMethod,
          ...(ob.recognitionMethod === 'ratable_over_time'
            ? { start: ob.recognitionStart, end: ob.recognitionEnd }
            : {}),
        },
      })),
    }),
  },
  generate_revenue_schedule: {
    capability: 'revenue.schedule.generate',
    entity: 'schedule',
    payload: (p) => fields(p, ['obligationId']),
  },
  recognize_revenue: {
    capability: 'revenue.recognize',
    payload: (p) => fields(p, ['obligationId', 'through']),
  },
  create_supplier: {
    capability: 'suppliers.create',
    entity: 'supplier',
    payload: (p) => fields(p, ['name', 'email', 'phone', 'address']),
  },
  create_purchase_order: {
    capability: 'procurement.create',
    entity: 'purchaseOrder',
    payload: (p) => ({
      ...fields(p, ['supplierId', 'notes', 'currency']),
      items: parsePurchaseLines(p.items).map((i) => ({
        sku: i.sku,
        name: i.name,
        quantity: String(i.quantity),
        unit_cost: i.unitCostExact,
      })),
    }),
  },
  receive_purchase_order: {
    capability: 'procurement.receive',
    entity: 'purchaseOrder',
    payload: (p) => ({
      purchase_order_id: p.purchaseOrderId,
      receipt: {
        ...fields(p, ['warehouseId', 'receivingLocationId']),
        items: p.items.map((i) => ({
          item_id: i.itemId,
          quantity_received: exactQuantity(i.quantityReceivedExact),
        })),
      },
    }),
  },
  submit_purchase_order: {
    capability: 'procurement.submit',
    entity: 'purchaseOrder',
    payload: (p) => fields(p, ['purchaseOrderId']),
  },
  approve_purchase_order: {
    capability: 'procurement.approve',
    entity: 'purchaseOrder',
    payload: (p) => fields(p, ['purchaseOrderId']),
  },
  send_purchase_order: {
    capability: 'procurement.send',
    entity: 'purchaseOrder',
    payload: (p) => fields(p, ['purchaseOrderId']),
  },
  cancel_purchase_order: {
    capability: 'procurement.cancel',
    entity: 'purchaseOrder',
    payload: (p) => fields(p, ['purchaseOrderId']),
  },
  update_supplier: {
    capability: 'suppliers.update',
    entity: 'supplier',
    payload: (p) => ({
      supplier_id: p.supplierId,
      changes: {
        ...fields(p, [
          'name',
          'contactName',
          'email',
          'phone',
          'website',
          'address',
          'city',
          'state',
          'postalCode',
          'country',
          'taxId',
          'currency',
          'leadTimeDays',
          'minimumOrder',
          'isActive',
          'notes',
        ]),
        ...(p.paymentTerms !== undefined
          ? {
              payment_terms: p.paymentTerms === '2_10_net_30' ? 'two_ten_net30' : p.paymentTerms,
            }
          : {}),
      },
    }),
  },
  update_purchase_order: {
    capability: 'procurement.update',
    entity: 'purchaseOrder',
    payload: (p) => ({
      purchase_order_id: p.purchaseOrderId,
      changes: {
        ...fields(p, [
          'expectedDate',
          'shipToAddress',
          'shipToCity',
          'shipToState',
          'shipToPostalCode',
          'shipToCountry',
          'taxAmount',
          'shippingCost',
          'discountAmount',
          'notes',
          'supplierNotes',
          'supplierReference',
        ]),
        ...(p.paymentTerms !== undefined
          ? {
              payment_terms: p.paymentTerms === '2_10_net_30' ? 'two_ten_net30' : p.paymentTerms,
            }
          : {}),
      },
    }),
  },
  acknowledge_purchase_order: {
    capability: 'procurement.acknowledge',
    entity: 'purchaseOrder',
    payload: (p) => fields(p, ['purchaseOrderId', 'supplierReference']),
  },
  hold_purchase_order: {
    capability: 'procurement.hold',
    entity: 'purchaseOrder',
    payload: (p) => fields(p, ['purchaseOrderId']),
  },
  complete_purchase_order: {
    capability: 'procurement.complete',
    entity: 'purchaseOrder',
    payload: (p) => fields(p, ['purchaseOrderId']),
  },
  add_purchase_order_item: {
    capability: 'procurement.item.add',
    entity: 'item',
    payload: (p) => ({
      purchase_order_id: p.purchaseOrderId,
      item: {
        sku: p.sku,
        name: p.name,
        quantity: exactQuantity(p.quantity),
        unit_cost: p.unitCost,
        ...fields(p, [
          'supplierSku',
          'unitOfMeasure',
          'taxAmount',
          'discountAmount',
          'expectedDate',
          'notes',
        ]),
      },
    }),
  },
  update_purchase_order_item: {
    capability: 'procurement.item.update',
    entity: 'item',
    payload: (p) => ({
      item_id: p.itemId,
      item: {
        sku: p.sku,
        name: p.name,
        quantity: exactQuantity(p.quantity),
        unit_cost: p.unitCost,
        ...fields(p, [
          'supplierSku',
          'unitOfMeasure',
          'taxAmount',
          'discountAmount',
          'expectedDate',
          'notes',
        ]),
      },
    }),
  },
  remove_purchase_order_item: {
    capability: 'procurement.item.remove',
    payload: (p) => fields(p, ['itemId']),
  },
  create_channel: {
    capability: 'channels.create',
    entity: 'channel',
    payload: (p) => ({
      ...fields(p, ['name', 'channelType', 'integration', 'defaultWarehouseId', 'tags']),
      channel_type: p.channelType?.toLowerCase(),
    }),
  },
  update_channel: {
    capability: 'channels.update',
    entity: 'channel',
    payload: (p) => ({
      id: p.channelId,
      changes: {
        ...fields(p, ['name', 'integration', 'status', 'defaultWarehouseId', 'tags']),
        status: p.status?.toLowerCase(),
      },
    }),
  },
  delete_channel: { capability: 'channels.delete', payload: (p) => ({ id: p.channelId }) },
  set_channel_lock: {
    capability: 'channels.lock.set',
    entity: 'channel',
    payload: (p) => ({ id: p.channelId, locked: p.locked }),
  },
  create_price_level: {
    capability: 'price_levels.create',
    entity: 'priceLevel',
    payload: (p) => ({
      ...fields(p, [
        'name',
        'code',
        'description',
        'adjustmentType',
        'adjustmentValue',
        'currency',
      ]),
      adjustment_type: p.adjustmentType?.toLowerCase() ?? 'none',
      adjustment_value: p.adjustmentValue ?? '0',
    }),
  },
  update_price_level: {
    capability: 'price_levels.update',
    entity: 'priceLevel',
    payload: (p) => ({
      id: p.priceLevelId,
      changes: {
        ...fields(p, ['name', 'description', 'adjustmentType', 'adjustmentValue', 'isActive']),
        adjustment_type: p.adjustmentType?.toLowerCase(),
      },
    }),
  },
  delete_price_level: {
    capability: 'price_levels.delete',
    payload: (p) => ({ id: p.priceLevelId }),
  },
  set_price_level_entry: {
    capability: 'price_levels.entry.set',
    entity: 'entry',
    payload: (p) => ({
      id: p.priceLevelId,
      product_id: p.productId,
      price: exactAmount(p.price, 'price'),
    }),
  },
  delete_price_level_entry: {
    capability: 'price_levels.entry.delete',
    payload: (p) => ({ id: p.priceLevelId, product_id: p.productId }),
  },
  create_price_schedule: {
    capability: 'price_schedules.create',
    entity: 'priceSchedule',
    payload: (p) => ({
      ...fields(p, ['name', 'code', 'currency', 'startsAt', 'endsAt', 'priority']),
      priority: p.priority ?? 0,
    }),
  },
  update_price_schedule: {
    capability: 'price_schedules.update',
    entity: 'priceSchedule',
    payload: (p) => ({
      id: p.priceScheduleId,
      changes: fields(p, ['name', 'code', 'startsAt', 'endsAt', 'isActive', 'priority']),
    }),
  },
  delete_price_schedule: {
    capability: 'price_schedules.delete',
    payload: (p) => ({ id: p.priceScheduleId }),
  },
  set_price_schedule_entry: {
    capability: 'price_schedules.entry.set',
    entity: 'entry',
    payload: (p) => ({
      id: p.priceScheduleId,
      product_id: p.productId,
      price: exactAmount(p.price, 'price'),
    }),
  },
  delete_price_schedule_entry: {
    capability: 'price_schedules.entry.delete',
    payload: (p) => ({ id: p.priceScheduleId, product_id: p.productId }),
  },
  create_integration_mapping: {
    capability: 'integration_mappings.create',
    entity: 'mapping',
    payload: (p) =>
      fields(p, ['integration', 'mappingGroup', 'fieldName', 'externalValue', 'internalValue']),
  },
  update_integration_mapping: {
    capability: 'integration_mappings.update',
    entity: 'mapping',
    payload: (p) => ({ id: p.id, changes: fields(p, ['internalValue', 'isActive']) }),
  },
  delete_integration_mapping: {
    capability: 'integration_mappings.delete',
    payload: (p) => ({ id: p.id }),
  },
  bulk_upsert_integration_mappings: {
    capability: 'integration_mappings.bulk_upsert',
    entity: 'affected',
    payload: (p) => ({
      items: p.items.map((i) =>
        fields(i, ['integration', 'mappingGroup', 'fieldName', 'externalValue', 'internalValue']),
      ),
    }),
  },
  create_integration_field_mapping: {
    capability: 'integration_field_mappings.create',
    entity: 'mapping',
    payload: (p) => ({
      ...fields(p, [
        'integrationAccount',
        'mappingGroup',
        'sourceField',
        'destinationField',
        'template',
        'transform',
        'fallback',
      ]),
      transform: p.transform?.toLowerCase(),
    }),
  },
  update_integration_field_mapping: {
    capability: 'integration_field_mappings.update',
    entity: 'mapping',
    payload: (p) => ({
      id: p.id,
      changes: {
        ...fields(p, ['destinationField', 'template', 'transform', 'fallback', 'isActive']),
        transform: p.transform?.toLowerCase(),
      },
    }),
  },
  delete_integration_field_mapping: {
    capability: 'integration_field_mappings.delete',
    payload: (p) => ({ id: p.id }),
  },
  bulk_create_integration_field_mappings: {
    capability: 'integration_field_mappings.bulk_create',
    entity: 'affected',
    payload: (p) => ({
      items: p.items.map((i) => ({
        ...fields(i, [
          'integrationAccount',
          'mappingGroup',
          'sourceField',
          'destinationField',
          'template',
          'transform',
          'fallback',
        ]),
        transform: i.transform?.toLowerCase(),
      })),
    }),
  },
  bulk_delete_integration_field_mappings: {
    capability: 'integration_field_mappings.bulk_delete',
    entity: 'affected',
    payload: (p) => fields(p, ['ids']),
  },
  create_supplier_sku: {
    capability: 'supplier_skus.create',
    entity: 'supplierSku',
    payload: (p) =>
      fields(p, [
        'productId',
        'supplierId',
        'sku',
        'unitCost',
        'currency',
        'minOrderQty',
        'leadTimeDays',
      ]),
  },
  update_supplier_sku: {
    capability: 'supplier_skus.update',
    entity: 'supplierSku',
    payload: (p) => ({
      id: p.supplierSkuId,
      changes: fields(p, [
        'sku',
        'unitCost',
        'currency',
        'minOrderQty',
        'leadTimeDays',
        'isPreferred',
      ]),
    }),
  },
  delete_supplier_sku: {
    capability: 'supplier_skus.delete',
    payload: (p) => ({ id: p.supplierSkuId }),
  },
  bulk_upsert_supplier_skus: {
    capability: 'supplier_skus.bulk_upsert',
    entity: 'upserted',
    payload: (p) => ({
      supplier_id: p.supplierId,
      items: p.items.map((i) => fields(i, ['productId', 'sku', 'unitCost'])),
    }),
  },
  create_unit_class: {
    capability: 'units.class.create',
    entity: 'unitClass',
    payload: (p) => fields(p, ['name', 'description']),
  },
  delete_unit_class: { capability: 'units.class.delete', payload: (p) => fields(p, ['id']) },
  create_unit_of_measure: {
    capability: 'units.unit.create',
    entity: 'unitOfMeasure',
    payload: (p) => fields(p, ['unitClassId', 'name', 'abbreviation', 'factor']),
  },
  set_base_unit_of_measure: {
    capability: 'units.unit.set_base',
    entity: 'unitOfMeasure',
    payload: (p) => fields(p, ['id']),
  },
  delete_unit_of_measure: { capability: 'units.unit.delete', payload: (p) => fields(p, ['id']) },
  create_unit_conversion_rule: {
    capability: 'units.rule.create',
    entity: 'rule',
    payload: (p) => ({
      ...fields(p, ['fromUomId', 'toUomId', 'factor', 'productId']),
      rule_type: p.ruleType.toUpperCase(),
    }),
  },
  delete_unit_conversion_rule: {
    capability: 'units.rule.delete',
    payload: (p) => fields(p, ['id']),
  },
  create_company: {
    capability: 'companies.create',
    entity: 'company',
    payload: (p) =>
      fields(p, ['name', 'reference', 'email', 'phone', 'currency', 'paymentTermsDays', 'tags']),
  },
  update_company: {
    capability: 'companies.update',
    entity: 'company',
    payload: (p) => ({
      id: p.companyId,
      changes: {
        ...fields(p, ['name', 'reference', 'email', 'phone', 'currency', 'paymentTermsDays']),
        status: p.status?.toLowerCase(),
      },
    }),
  },
  delete_company: { capability: 'companies.delete', payload: (p) => ({ id: p.companyId }) },
  create_company_contact: {
    capability: 'companies.create_contact',
    entity: 'contact',
    payload: (p) => fields(p, ['firstName', 'lastName', 'email', 'phone', 'title', 'companyIds']),
  },
  create_production_batch: {
    capability: 'production_batches.create',
    entity: 'productionBatch',
    payload: (p) =>
      fields(p, ['name', 'vendorId', 'workOrderIds', 'notes', 'scheduledStart', 'scheduledEnd']),
  },
  update_production_batch: {
    capability: 'production_batches.update',
    entity: 'productionBatch',
    payload: (p) => ({
      id: p.batchId,
      changes: fields(p, ['name', 'vendorId', 'status', 'notes', 'scheduledStart', 'scheduledEnd']),
    }),
  },
  delete_production_batch: {
    capability: 'production_batches.delete',
    payload: (p) => ({ id: p.batchId }),
  },
  add_production_batch_work_orders: {
    capability: 'production_batches.add_work_orders',
    entity: 'productionBatch',
    payload: (p) => ({ id: p.batchId, work_order_ids: p.workOrderIds }),
  },
  remove_production_batch_work_order: {
    capability: 'production_batches.remove_work_order',
    entity: 'productionBatch',
    payload: (p) => ({ id: p.batchId, work_order_id: p.workOrderId }),
  },
  create_shipping_zone: {
    capability: 'shipping_zones.create',
    entity: 'zone',
    payload: (p) => ({
      ...fields(p, ['name', 'countries', 'priority']),
      regions: p.regions ?? [],
      postal_codes: p.postalCodes ?? [],
    }),
  },
  update_shipping_zone: {
    capability: 'shipping_zones.update',
    entity: 'zone',
    payload: (p) => ({
      id: p.zoneId,
      changes: fields(p, ['name', 'countries', 'regions', 'postalCodes', 'priority', 'isActive']),
    }),
  },
  create_shipping_method: {
    capability: 'zone_shipping_methods.create',
    entity: 'method',
    payload: (p) => ({
      ...fields(p, ['zoneId', 'name', 'carrier', 'minDeliveryDays', 'maxDeliveryDays']),
      base_rate: exactValue(p.baseRate, 'baseRate'),
      method_type: p.methodType ?? 'flat',
      currency: p.currency ?? 'USD',
      conditions: (p.conditions ?? []).map((c) =>
        Object.fromEntries(
          Object.entries(fields(c, ['minWeight', 'maxWeight', 'minPrice', 'maxPrice', 'rate'])).map(
            ([k, v]) => [k, exactValue(v, k)],
          ),
        ),
      ),
    }),
  },
  create_gift_card: {
    capability: 'gift_cards.create',
    entity: 'giftCard',
    payload: (p) => ({
      ...fields(p, ['code', 'recipientEmail', 'senderName', 'message', 'expiresAt']),
      initial_balance: exactValue(p.initialBalance, 'initialBalance'),
      currency: p.currency ?? 'USD',
    }),
  },
  charge_gift_card: {
    capability: 'gift_cards.charge',
    entity: 'transaction',
    payload: (p) => ({
      id: p.giftCardId,
      amount: exactValue(p.amount, 'amount'),
      reference_id: p.orderId,
    }),
  },
  refund_to_gift_card: {
    capability: 'gift_cards.refund',
    entity: 'transaction',
    payload: (p) => ({
      id: p.giftCardId,
      amount: exactValue(p.amount, 'amount'),
      reference_id: p.orderId,
    }),
  },
  apply_store_credit: {
    capability: 'store_credits.apply',
    entity: 'transaction',
    payload: (p) => ({
      id: p.creditId,
      amount: exactValue(p.amount, 'amount'),
      reference_id: p.orderId,
    }),
  },
  disable_gift_card: {
    capability: 'gift_cards.disable',
    entity: 'giftCard',
    payload: (p) => ({ id: p.giftCardId }),
  },
  create_store_credit: {
    capability: 'store_credits.create',
    entity: 'credit',
    payload: (p) => ({
      ...fields(p, ['customerId', 'referenceId', 'note', 'expiresAt']),
      amount: exactValue(p.amount, 'amount'),
      currency: p.currency ?? 'USD',
      reason: p.reason ?? 'return',
    }),
  },
  adjust_store_credit: {
    capability: 'store_credits.adjust',
    entity: 'credit',
    payload: (p) => ({
      id: p.creditId,
      changes: {
        amount: exactValue(p.amount, 'amount'),
        note: p.reason,
        reference_id: p.referenceId,
      },
    }),
  },
  capture_stock_snapshot: {
    capability: 'stock_snapshots.capture',
    entity: 'snapshot',
    payload: (p) => fields(p, ['label']),
  },
  delete_stock_snapshot: { capability: 'stock_snapshots.delete', payload: (p) => ({ id: p.id }) },
  delete_topology_snapshot: {
    capability: 'topology_snapshots.delete',
    payload: (p) => ({ id: p.id }),
  },
  delete_search_config: { capability: 'search_configs.delete', payload: (p) => ({ id: p.id }) },
  capture_topology_snapshot: {
    capability: 'topology_snapshots.capture',
    entity: 'snapshot',
    payload: (p) => ({
      ...fields(p, [
        'channelsTotal',
        'channelsActive',
        'warehousesTotal',
        'productsTotal',
        'openOrders',
      ]),
      signals: p.signals === undefined ? null : JSON.parse(p.signals),
    }),
  },
  record_activity: {
    capability: 'activity_logs.record',
    entity: 'entry',
    payload: (p) => fields(p, ['subjectType', 'subjectId', 'action', 'summary']),
  },
  create_segment: {
    capability: 'segments.create',
    entity: 'segment',
    payload: (p) => ({
      ...fields(p, ['name', 'description']),
      segment_type: p.type ?? 'dynamic',
      rules: segmentRules(p),
    }),
  },
  update_segment: {
    capability: 'segments.update',
    entity: 'segment',
    payload: (p) => ({
      id: p.segmentId,
      changes: { ...fields(p, ['name', 'description']), rules: segmentRules(p) },
    }),
  },
  create_search_config: {
    capability: 'search_configs.create',
    entity: 'searchConfig',
    payload: (p) => searchConfigFields(p, true),
  },
  update_search_config: {
    capability: 'search_configs.update',
    entity: 'searchConfig',
    variant: {
      capability: 'search_configs.update_activation',
      matches: (p) => isPresent(p?.isActive),
    },
    payload: (p) => ({ id: p.id, changes: searchConfigFields(p, false) }),
  },
  set_active_search_config: {
    capability: 'search_configs.set_active',
    entity: 'searchConfig',
    payload: (p) => ({ id: p.id }),
  },
  create_prepayment: {
    capability: 'prepayments.create',
    entity: 'prepayment',
    payload: (p) => fields(p, ['supplierId', 'amount', 'currency', 'method', 'reference', 'memo']),
  },
  apply_prepayment: {
    capability: 'prepayments.apply',
    entity: 'prepayment',
    payload: (p) => ({
      id: p.prepaymentId,
      changes: fields(p, ['targetType', 'targetId', 'amount']),
    }),
  },
  reverse_prepayment_application: {
    capability: 'prepayments.reverse_application',
    entity: 'prepayment',
    payload: (p) => ({ id: p.prepaymentId, application_id: p.applicationId }),
  },
  refund_prepayment: {
    capability: 'prepayments.refund',
    entity: 'prepayment',
    payload: (p) => ({ id: p.prepaymentId }),
  },
  create_vendor_credit: {
    capability: 'vendor_credits.create',
    entity: 'vendorCredit',
    payload: (p) => fields(p, ['supplierId', 'vendorReturnId', 'amount', 'currency', 'memo']),
  },
  apply_vendor_credit: {
    capability: 'vendor_credits.apply',
    entity: 'vendorCredit',
    payload: (p) => ({
      id: p.vendorCreditId,
      changes: fields(p, ['targetType', 'targetId', 'amount']),
    }),
  },
  reverse_vendor_credit_application: {
    capability: 'vendor_credits.reverse_application',
    entity: 'vendorCredit',
    payload: (p) => ({ id: p.vendorCreditId, application_id: p.applicationId }),
  },
  cancel_vendor_credit: {
    capability: 'vendor_credits.cancel',
    entity: 'vendorCredit',
    payload: (p) => ({ id: p.vendorCreditId }),
  },
  create_payment_obligation: {
    capability: 'payment_obligations.create',
    entity: 'obligation',
    payload: (p) =>
      fields(p, ['supplierId', 'purchaseOrderId', 'amount', 'dueDate', 'currency', 'notes']),
  },
  record_payment_obligation_payment: {
    capability: 'payment_obligations.record_payment',
    entity: 'obligation',
    payload: (p) => fields(p, ['id', 'amount']),
  },
  set_payment_obligation_status: {
    capability: 'payment_obligations.set_status',
    entity: 'obligation',
    payload: (p) => fields(p, ['id', 'status']),
  },
  link_payment_obligation_bill: {
    capability: 'payment_obligations.link_bill',
    entity: 'obligation',
    payload: (p) => fields(p, ['id', 'billId']),
  },
  create_edi_document: {
    capability: 'edi_documents.create',
    entity: 'document',
    payload: (p) => ({
      ...fields(p, ['documentType', 'partner', 'reference', 'payload']),
      direction: p.direction ?? 'inbound',
    }),
  },
  set_edi_document_status: {
    capability: 'edi_documents.set_status',
    entity: 'document',
    payload: (p) => ({ id: p.documentId, ...fields(p, ['status', 'errorMessage']) }),
  },
  create_vendor_return: {
    capability: 'vendor_returns.create',
    entity: 'vendorReturn',
    payload: (p) => ({
      ...fields(p, ['supplierId', 'warehouseId', 'purchaseOrderId', 'currency', 'notes']),
      items: p.items.map((i) => ({
        ...fields(i, ['productId', 'sku', 'sourceLocationId', 'lotId', 'quantity', 'unitCost']),
        reason: i.reason ?? 'defective',
      })),
    }),
  },
  submit_vendor_return: {
    capability: 'vendor_returns.submit',
    entity: 'vendorReturn',
    payload: (p) => fields(p, ['id']),
  },
  cancel_vendor_return: {
    capability: 'vendor_returns.cancel',
    entity: 'vendorReturn',
    payload: (p) => fields(p, ['id']),
  },
  process_vendor_return: {
    capability: 'vendor_returns.process',
    entity: 'vendorReturn',
    payload: (p) => ({ id: p.id, generate_credit: p.generateCredit ?? true }),
  },
  ingest_purgatory_order: {
    capability: 'purgatory.ingest',
    entity: 'order',
    payload: (p) => ({
      ...fields(p, ['externalOrderId', 'channelId', 'externalStatus']),
      metadata: p.metadata === undefined ? null : JSON.parse(p.metadata),
      items: p.items.map((i) => fields(i, ['externalSku', 'quantity', 'productId'])),
    }),
  },
  map_purgatory_line: {
    capability: 'purgatory.map_line',
    entity: 'order',
    payload: (p) => ({
      ...fields(p, ['id', 'lineId']),
      changes: fields(p, ['productId', 'ignoreItem', 'nonPhysical']),
    }),
  },
  post_purgatory_order: {
    capability: 'purgatory.post',
    entity: 'order',
    payload: (p) => fields(p, ['id']),
  },
  delete_purgatory_order: { capability: 'purgatory.delete', payload: (p) => fields(p, ['id']) },
  create_fraud_rule: {
    capability: 'fraud.create_rule',
    entity: 'rule',
    payload: (p) => fields(p, ['name', 'description', 'signalType', 'threshold', 'action']),
  },
  update_fraud_rule: {
    capability: 'fraud.update_rule',
    entity: 'rule',
    payload: (p) => ({
      id: p.ruleId,
      changes: fields(p, ['name', 'description', 'threshold', 'action', 'enabled']),
    }),
  },
  assess_order_fraud: {
    capability: 'fraud.create_assessment',
    entity: 'assessment',
    payload: (p) => ({
      order_id: p.orderId,
      signals: p.signals.map((s) => fields(s, ['signalType', 'score', 'details'])),
    }),
  },
  review_flagged_order: {
    capability: 'fraud.review_assessment',
    entity: 'assessment',
    payload: (p) => ({ order_id: p.orderId, decision: p.decision, notes: p.reason }),
  },
  create_wishlist: {
    capability: 'wishlists.create',
    entity: 'wishlist',
    payload: (p) => {
      if (p.visibility === 'shared') throw new Error('Shared wishlists are unsupported');
      return {
        customer_id: p.customerId,
        name: p.name ?? 'My Wishlist',
        is_public: p.visibility === 'public',
      };
    },
  },
  add_to_wishlist: {
    capability: 'wishlists.add_item',
    entity: 'item',
    payload: (p) => ({
      id: p.wishlistId,
      changes: fields(p, ['productId', 'variantId', 'priority', 'note']),
    }),
  },
  remove_from_wishlist: {
    capability: 'wishlists.remove_item',
    payload: (p) => ({ id: p.wishlistId, product_id: p.itemId }),
  },
  create_reward: {
    capability: 'rewards.create',
    entity: 'reward',
    payload: (p) =>
      fields(p, ['programId', 'name', 'description', 'pointsCost', 'rewardType', 'value']),
  },
  create_loyalty_program: {
    capability: 'loyalty.create',
    entity: 'program',
    payload: (p) => ({
      ...fields(p, ['name', 'description']),
      points_per_dollar: p.pointsPerDollar ?? 1,
      tiers: (p.tiers ?? []).map((t) => ({
        ...fields(t, ['name', 'minPoints']),
        multiplier: t.multiplier ?? 1,
        perks: t.perks ?? [],
      })),
    }),
  },
  enroll_customer: {
    capability: 'loyalty.enroll',
    entity: 'account',
    payload: (p) => fields(p, ['customerId', 'programId']),
  },
  earn_points: {
    capability: 'loyalty.points.earn',
    entity: 'transaction',
    payload: (p) => ({
      ...fields(p, ['programId', 'customerId', 'points']),
      reference_id: p.orderId,
      description: p.note ? (p.reason ?? 'manual') + ': ' + p.note : (p.reason ?? 'manual'),
    }),
  },
  redeem_points: {
    capability: 'loyalty.points.redeem',
    entity: 'transaction',
    payload: (p) => ({
      ...fields(p, ['programId', 'customerId', 'points']),
      reference_id: p.orderId,
      description: p.note,
      reward_id: p.rewardId,
    }),
  },
  create_review: {
    capability: 'reviews.create',
    entity: 'review',
    payload: (p) => fields(p, ['orderId', 'productId', 'customerId', 'rating', 'title', 'body']),
  },
  approve_review: {
    capability: 'reviews.approve',
    entity: 'review',
    payload: (p) => ({ id: p.reviewId }),
  },
  reject_review: {
    capability: 'reviews.reject',
    entity: 'review',
    payload: (p) => ({ id: p.reviewId, reason: p.reason }),
  },
  flag_review: {
    capability: 'reviews.flag',
    entity: 'review',
    payload: (p) => ({ id: p.reviewId, reason: p.reason, details: p.details }),
  },
  delete_cart: { capability: 'carts.delete', payload: (p) => ({ cart_id: p.cartId }) },
  clear_cart_items: { capability: 'carts.items.clear', payload: (p) => ({ cart_id: p.cartId }) },
  remove_cart_discount: {
    capability: 'carts.discount.remove',
    entity: 'cart',
    payload: (p) => ({ cart_id: p.cartId }),
  },
  mark_cart_ready_for_payment: {
    capability: 'carts.ready_for_payment',
    entity: 'cart',
    payload: (p) => ({ cart_id: p.cartId }),
  },
  begin_cart_checkout: {
    capability: 'carts.checkout.begin',
    entity: 'cart',
    payload: (p) => ({ cart_id: p.cartId }),
  },
  cancel_cart: {
    capability: 'carts.cancel',
    entity: 'cart',
    payload: (p) => ({ cart_id: p.cartId }),
  },
  abandon_cart: {
    capability: 'carts.abandon',
    entity: 'cart',
    payload: (p) => ({ cart_id: p.cartId }),
  },
  expire_cart: {
    capability: 'carts.expire',
    entity: 'cart',
    payload: (p) => ({ cart_id: p.cartId }),
  },
  reserve_cart_inventory: {
    capability: 'carts.inventory.reserve',
    entity: 'cart',
    payload: (p) => ({ cart_id: p.cartId }),
  },
  release_cart_inventory: {
    capability: 'carts.inventory.release',
    entity: 'cart',
    payload: (p) => ({ cart_id: p.cartId }),
  },
  recalculate_cart: {
    capability: 'carts.recalculate',
    entity: 'cart',
    payload: (p) => ({ cart_id: p.cartId }),
  },
  update_cart_item: {
    capability: 'carts.item.update',
    entity: 'item',
    payload: (p) => ({ item_id: p.itemId, quantity: p.quantity }),
  },
  remove_cart_item: { capability: 'carts.item.remove', payload: (p) => ({ item_id: p.itemId }) },
  update_cart: {
    capability: 'carts.update',
    entity: 'cart',
    variant: { capability: 'carts.update_with_coupon', matches: (p) => isPresent(p?.couponCode) },
    payload: (p) =>
      fields(p, [
        'cartId',
        'customerName',
        'customerEmail',
        'customerPhone',
        'shippingMethod',
        'notes',
        'couponCode',
      ]),
  },
  set_cart_billing_address: {
    capability: 'carts.billing_address.set',
    entity: 'cart',
    payload: (p) => ({
      cart_id: p.cartId,
      address: fields(p, [
        'firstName',
        'lastName',
        'line1',
        'line2',
        'city',
        'state',
        'postalCode',
        'country',
        'phone',
        'email',
      ]),
    }),
  },
  set_cart_shipping: {
    capability: 'carts.shipping.set',
    entity: 'cart',
    payload: (p) => ({
      cart_id: p.cartId,
      shipping: {
        shipping_address: fields(p, [
          'firstName',
          'lastName',
          'line1',
          'line2',
          'city',
          'state',
          'postalCode',
          'country',
          'phone',
          'email',
        ]),
        ...fields(p, ['shippingMethod', 'shippingCarrier']),
        shipping_amount:
          p.shippingAmount === undefined
            ? undefined
            : exactValue(p.shippingAmount, 'shippingAmount'),
      },
    }),
  },
  set_cart_tax: {
    capability: 'carts.tax.set',
    entity: 'cart',
    payload: (p) => ({ cart_id: p.cartId, amount: exactValue(p.taxAmount, 'taxAmount') }),
  },
  update_customer: {
    capability: 'customers.update',
    entity: 'customer',
    variant: { capability: 'customers.update_status', matches: (p) => isPresent(p?.status) },
    payload: (p) => ({
      id: p.customerId,
      changes: fields(p, ['email', 'firstName', 'lastName', 'phone', 'status', 'acceptsMarketing']),
    }),
  },
  delete_customer: { capability: 'customers.delete', payload: (p) => ({ id: p.customerId }) },
  update_product: {
    capability: 'products.update',
    entity: 'product',
    variant: { capability: 'products.update_status', matches: (p) => isPresent(p?.status) },
    payload: (p) => ({
      id: p.productId,
      changes: fields(p, ['name', 'slug', 'description', 'status']),
    }),
  },
  delete_product: { capability: 'products.delete', payload: (p) => ({ id: p.productId }) },
  activate_product: {
    capability: 'products.activate',
    entity: 'product',
    payload: (p) => ({ id: p.productId }),
  },
  archive_product: {
    capability: 'products.archive',
    entity: 'product',
    payload: (p) => ({ id: p.productId }),
  },
  find_or_create_customer: {
    capability: 'customers.find_or_create',
    entity: 'customer',
    payload: (p) => fields(p, ['email', 'firstName', 'lastName', 'phone', 'acceptsMarketing']),
  },
  add_customer_address: {
    capability: 'customers.address.add',
    entity: 'address',
    payload: (p) =>
      fields(p, [
        'customerId',
        'addressType',
        'firstName',
        'lastName',
        'company',
        'line1',
        'line2',
        'city',
        'state',
        'postalCode',
        'country',
        'phone',
        'isDefault',
      ]),
  },
  update_customer_address: {
    capability: 'customers.address.update',
    entity: 'address',
    payload: (p) => ({
      address_id: p.addressId,
      changes: fields(p, [
        'customerId',
        'addressType',
        'firstName',
        'lastName',
        'company',
        'line1',
        'line2',
        'city',
        'state',
        'postalCode',
        'country',
        'phone',
        'isDefault',
      ]),
    }),
  },
  delete_customer_address: {
    capability: 'customers.address.delete',
    payload: (p) => fields(p, ['addressId']),
  },
  set_default_customer_address: {
    capability: 'customers.address.set_default',
    payload: (p) => fields(p, ['customerId', 'addressId', 'addressType']),
  },
  add_product_variant: {
    capability: 'products.variant.add',
    entity: 'variant',
    payload: (p) => ({
      id: p.productId,
      variant: {
        ...fields(p, ['sku', 'name']),
        price: exactValue(p.price, 'price'),
        compare_at_price:
          p.compareAtPrice === undefined
            ? undefined
            : exactValue(p.compareAtPrice, 'compareAtPrice'),
      },
    }),
  },
  update_product_variant: {
    capability: 'products.variant.update',
    entity: 'variant',
    payload: (p) => ({
      id: p.variantId,
      variant: {
        ...fields(p, ['sku', 'name']),
        price: exactValue(p.price, 'price'),
        compare_at_price:
          p.compareAtPrice === undefined
            ? undefined
            : exactValue(p.compareAtPrice, 'compareAtPrice'),
      },
    }),
  },
  delete_product_variant: {
    capability: 'products.variant.delete',
    payload: (p) => ({ id: p.variantId }),
  },
  update_shipment: {
    capability: 'shipments.update',
    entity: 'shipment',
    variant: { capability: 'shipments.update_status', matches: (p) => isPresent(p?.status) },
    payload: (p) => ({
      id: p.shipmentId,
      ...fields(p, [
        'status',
        'carrier',
        'trackingNumber',
        'recipientName',
        'recipientEmail',
        'recipientPhone',
        'shippingAddress',
        'notes',
        'expectedVersion',
      ]),
      carrier: p.carrier
        ? normalizeEnum(p.carrier, { fedex: 'fed_ex', ontrac: 'on_trac', lasership: 'laser_ship' })
        : undefined,
    }),
  },
  ship_shipment: {
    capability: 'shipments.ship',
    entity: 'shipment',
    payload: (p) => ({ id: p.shipmentId, ...fields(p, ['expectedVersion', 'trackingNumber']) }),
  },
  deliver_shipment: {
    capability: 'shipments.deliver',
    entity: 'shipment',
    payload: (p) => ({ id: p.shipmentId, ...fields(p, ['expectedVersion']) }),
  },
  cancel_shipment: {
    capability: 'shipments.cancel',
    entity: 'shipment',
    payload: (p) => ({ id: p.shipmentId, ...fields(p, ['expectedVersion']) }),
  },
  add_shipment_item: {
    capability: 'shipments.item.add',
    entity: 'item',
    payload: (p) => ({
      id: p.shipmentId,
      expected_version: p.expectedVersion,
      item: fields(p, ['sku', 'name', 'quantity', 'orderItemId', 'productId']),
    }),
  },
  remove_shipment_item: {
    capability: 'shipments.item.remove',
    payload: (p) => fields(p, ['itemId', 'expectedVersion']),
  },
  create_order: {
    capability: 'orders.create',
    entity: 'order',
    payload: (p) => ({
      ...fields(p, ['cartId', 'customerId', 'notes', 'couponCode', 'discountAmount']),
      currency: p.currency ?? 'USD',
      items: p.items.map((i) => ({
        ...fields(i, ['sku', 'name', 'quantity']),
        unit_price: exactValue(i.unitPrice, 'unitPrice'),
      })),
    }),
  },
  create_inspection: {
    capability: 'quality.inspection.create',
    entity: 'inspection',
    payload: (p) => ({
      ...fields(p, ['referenceType', 'referenceId', 'notes']),
      inspection_type: normalizeEnum(p.inspectionType, { inprocess: 'in_process' }),
      inspector_id: p.assignedTo,
      items: (p.items ?? []).map((line) => ({
        ...fields(line, ['sku', 'lotNumber', 'serialNumber']),
        quantity_to_inspect: exactQuantity(line.quantityToInspect),
      })),
    }),
  },
  start_inspection: {
    capability: 'quality.inspection.start',
    entity: 'inspection',
    payload: (p) => fields(p, ['inspectionId']),
  },
  complete_inspection: {
    capability: 'quality.inspection.complete',
    entity: 'inspection',
    payload: (p) => fields(p, ['inspectionId']),
  },
  create_ncr: {
    capability: 'quality.ncr.create',
    entity: 'ncr',
    payload: (p) => ({
      ...fields(p, ['sku', 'description', 'lotNumber']),
      severity: p.severity.toLowerCase(),
      source: normalizeEnum(p.source, {
        production: 'production_defect',
        customer: 'customer_complaint',
        supplier: 'supplier_issue',
      }),
      quantity_affected: exactQuantity(p.quantityAffected),
    }),
  },
  close_ncr: {
    capability: 'quality.ncr.close',
    entity: 'ncr',
    payload: (p) => fields(p, ['ncrId', 'disposition', 'dispositionQuantity']),
  },
  create_quality_hold: {
    capability: 'quality.hold.create',
    entity: 'hold',
    payload: (p) => ({
      ...fields(p, ['sku', 'lotNumber', 'locationId', 'reason']),
      quantity: exactQuantity(p.quantityHeld),
      hold_type: normalizeEnum(p.holdType, {
        qualityinspection: 'quality_inspection',
        damage: 'damaged',
        regulatory: 'regulatory_hold',
        customerreturn: 'customer_return',
        investigation: 'investigation_hold',
      }),
    }),
  },
  release_quality_hold: {
    capability: 'quality.hold.release',
    entity: 'hold',
    payload: (p) => fields(p, ['holdId', 'notes']),
  },
  update_inspection: {
    capability: 'quality.inspection.update',
    entity: 'inspection',
    payload: (p) => fields(p, ['inspectionId', 'status', 'inspectorId', 'scheduledAt', 'notes']),
  },
  record_inspection_result: {
    capability: 'quality.inspection.result.record',
    entity: 'item',
    payload: (p) => ({
      ...fields(p, ['itemId', 'quantityPassed', 'quantityFailed', 'result', 'notes']),
      defect_codes: p.defectCodes ?? [],
      measurements: p.measurements ? JSON.parse(p.measurements) : undefined,
    }),
  },
  cancel_ncr: {
    capability: 'quality.ncr.cancel',
    entity: 'ncr',
    payload: (p) => fields(p, ['ncrId']),
  },
  create_defect_code: {
    capability: 'quality.defect_code.create',
    entity: 'defectCode',
    payload: (p) => fields(p, ['code', 'name', 'description', 'category', 'severity']),
  },
  deactivate_defect_code: {
    capability: 'quality.defect_code.deactivate',
    payload: (p) => fields(p, ['defectCodeId']),
  },
  create_lot: {
    capability: 'lots.create',
    entity: 'lot',
    payload: (params) => ({
      ...fields(params, [
        'sku',
        'lotNumber',
        'productionDate',
        'expirationDate',
        'initialLocationId',
      ]),
      supplier_lot: params.supplierLotNumber,
      quantity: exactQuantity(params.quantityProduced),
    }),
  },
  quarantine_lot: {
    capability: 'lots.quarantine',
    entity: 'lot',
    payload: (params) => fields(params, ['lotId', 'reason']),
  },
  release_lot_quarantine: {
    capability: 'lots.release_quarantine',
    entity: 'lot',
    payload: (params) => fields(params, ['lotId']),
  },
  update_lot: {
    capability: 'lots.update',
    entity: 'lot',
    payload: (params) => ({
      lot_id: params.lotId,
      changes: {
        ...fields(params, ['status', 'expirationDate', 'bestBeforeDate', 'notes']),
        cost_per_unit: isPresent(params.costPerUnit)
          ? exactAmount(params.costPerUnit, 'costPerUnit')
          : undefined,
        attributes: params.attributes ? JSON.parse(params.attributes) : undefined,
      },
    }),
  },
  adjust_lot: {
    capability: 'lots.adjust',
    entity: 'transaction',
    payload: (params) => ({
      ...fields(params, ['lotId', 'reason', 'referenceType', 'referenceId', 'locationId']),
      quantity_change: exactAmount(params.quantityChange, 'quantityChange'),
    }),
  },
  consume_lot: {
    capability: 'lots.consume',
    entity: 'transaction',
    payload: (params) => ({
      ...fields(params, ['lotId', 'referenceType', 'referenceId', 'locationId']),
      quantity: exactAmount(params.quantity, 'quantity'),
    }),
  },
  reserve_lot: {
    capability: 'lots.reserve',
    entity: 'reservationId',
    payload: (params) => ({
      ...fields(params, ['lotId', 'referenceType', 'referenceId', 'expiresInSeconds']),
      quantity: exactAmount(params.quantity, 'quantity'),
    }),
  },
  release_lot_reservation: {
    capability: 'lots.reservation.release',
    payload: (params) => fields(params, ['reservationId']),
  },
  confirm_lot_reservation: {
    capability: 'lots.reservation.confirm',
    entity: 'transaction',
    payload: (params) => fields(params, ['reservationId']),
  },
  transfer_lot: {
    capability: 'lots.transfer',
    entity: 'transaction',
    payload: (params) => ({
      ...fields(params, ['lotId', 'fromLocationId', 'toLocationId', 'reason']),
      quantity: exactAmount(params.quantity, 'quantity'),
    }),
  },
  split_lot: {
    capability: 'lots.split',
    entity: 'lot',
    payload: (params) => ({
      ...fields(params, ['lotId', 'newLotNumber', 'reason']),
      quantity: exactAmount(params.quantity, 'quantity'),
    }),
  },
  merge_lots: {
    capability: 'lots.merge',
    entity: 'lot',
    payload: (params) => fields(params, ['sourceLotIds', 'targetLotNumber', 'reason']),
  },
  add_lot_certificate: {
    capability: 'lots.certificate.add',
    entity: 'certificate',
    payload: (params) =>
      fields(params, [
        'lotId',
        'certificateType',
        'certificateNumber',
        'documentUrl',
        'issuedBy',
        'issuedAt',
        'expiresAt',
        'notes',
      ]),
  },
  create_serial: {
    capability: 'serials.create',
    entity: 'serial',
    payload: (params) => fields(params, ['sku', 'serial', 'lotNumber', 'manufacturedAt']),
  },
  quarantine_serial: {
    capability: 'serials.quarantine',
    entity: 'serial',
    payload: (params) => fields(params, ['serialId', 'reason']),
  },
  mark_serial_sold: {
    capability: 'serials.sell',
    entity: 'serial',
    payload: (params) => fields(params, ['serialId', 'customerId', 'orderId']),
  },
  update_serial: {
    capability: 'serials.update',
    entity: 'serial',
    payload: (params) => ({
      serial_id: params.serialId,
      changes: {
        ...fields(params, ['status', 'locationId', 'lotId', 'warrantyId', 'notes']),
        attributes: params.attributes ? JSON.parse(params.attributes) : undefined,
      },
    }),
  },
  change_serial_status: {
    capability: 'serials.status.change',
    entity: 'serial',
    payload: (params) =>
      fields(params, [
        'serialId',
        'newStatus',
        'referenceType',
        'referenceId',
        'locationId',
        'ownerId',
        'ownerType',
        'notes',
      ]),
  },
  reserve_serial: {
    capability: 'serials.reserve',
    entity: 'reservation',
    payload: (params) =>
      fields(params, ['serialId', 'referenceType', 'referenceId', 'expiresInSeconds']),
  },
  release_serial_reservation: {
    capability: 'serials.reservation.release',
    payload: (params) => fields(params, ['reservationId']),
  },
  confirm_serial_reservation: {
    capability: 'serials.reservation.confirm',
    payload: (params) => fields(params, ['reservationId']),
  },
  move_serial: {
    capability: 'serials.move',
    entity: 'serial',
    payload: (params) => fields(params, ['serialId', 'toLocationId', 'notes']),
  },
  transfer_serial_ownership: {
    capability: 'serials.ownership.transfer',
    entity: 'serial',
    payload: (params) =>
      fields(params, [
        'serialId',
        'newOwnerId',
        'newOwnerType',
        'referenceType',
        'referenceId',
        'notes',
      ]),
  },
  mark_serial_shipped: {
    capability: 'serials.ship',
    entity: 'serial',
    payload: (params) => fields(params, ['serialId', 'shipmentId']),
  },
  mark_serial_returned: {
    capability: 'serials.return',
    entity: 'serial',
    payload: (params) => fields(params, ['serialId', 'returnId']),
  },
  activate_serial: {
    capability: 'serials.activate',
    entity: 'serial',
    payload: (params) => fields(params, ['serialId']),
  },
  release_serial_quarantine: {
    capability: 'serials.release_quarantine',
    entity: 'serial',
    payload: (params) => fields(params, ['serialId']),
  },
  quarantine_serials_for_lot: {
    capability: 'serials.lot.quarantine',
    entity: 'count',
    payload: (params) => fields(params, ['lotId', 'reason']),
  },
  release_serials_quarantine_for_lot: {
    capability: 'serials.lot.release_quarantine',
    entity: 'count',
    payload: (params) => fields(params, ['lotId']),
  },
  scrap_serial: {
    capability: 'serials.scrap',
    entity: 'serial',
    payload: (params) => fields(params, ['serialId', 'reason']),
  },
  create_inbound_shipment: {
    capability: 'warehouse.inbound.create',
    entity: 'inboundShipment',
    payload: (params) => ({
      ...fields(params, [
        'supplierId',
        'purchaseOrderId',
        'warehouseId',
        'carrier',
        'trackingNumber',
        'expectedAt',
        'notes',
      ]),
      items: params.items.map((item) => ({
        ...fields(item, ['productId', 'sku']),
        quantity_expected: exactQuantity(item.quantityExpected),
      })),
    }),
  },
  mark_inbound_shipment_in_transit: {
    capability: 'warehouse.inbound.in_transit',
    entity: 'inboundShipment',
    payload: (params) => fields(params, ['shipmentId']),
  },
  mark_inbound_shipment_arrived: {
    capability: 'warehouse.inbound.arrive',
    entity: 'inboundShipment',
    payload: (params) => fields(params, ['shipmentId']),
  },
  cancel_inbound_shipment: {
    capability: 'warehouse.inbound.cancel',
    entity: 'inboundShipment',
    payload: (params) => fields(params, ['shipmentId']),
  },
  receive_inbound_shipment_line: {
    capability: 'warehouse.inbound.receive_line',
    entity: 'inboundShipment',
    payload: (params) => ({
      ...fields(params, ['shipmentId', 'itemId']),
      quantity: exactQuantity(params.quantity),
    }),
  },
  create_transfer_order: {
    capability: 'transfers.create',
    entity: 'transferOrder',
    payload: (params) => ({
      ...fields(params, [
        'sourceLocationId',
        'destinationLocationId',
        'sourceWarehouseId',
        'destinationWarehouseId',
        'expectedAt',
        'notes',
      ]),
      items: params.items.map((item) => ({
        ...fields(item, ['sku', 'lotId', 'productId']),
        quantity: exactAmount(item.quantity, 'quantity'),
      })),
    }),
  },
  cancel_transfer_order: {
    capability: 'transfers.cancel',
    entity: 'transferOrder',
    payload: (params) => fields(params, ['transferOrderId']),
  },
  ship_transfer_order: {
    capability: 'transfers.ship',
    entity: 'transferOrder',
    payload: (params) => fields(params, ['transferOrderId']),
  },
  complete_transfer_order_receiving: {
    capability: 'transfers.complete',
    entity: 'transferOrder',
    payload: (params) => fields(params, ['transferOrderId']),
  },
  receive_transfer_order_line: {
    capability: 'transfers.receive_line',
    entity: 'transferOrder',
    payload: (params) => ({
      ...fields(params, ['transferOrderId', 'itemId']),
      quantity: exactAmount(params.quantity, 'quantity'),
    }),
  },
  cancel_put_away: {
    capability: 'receiving.put_away.cancel',
    entity: 'putAway',
    payload: (params) => fields(params, ['putAwayId']),
  },
  create_warehouse: {
    capability: 'warehouse.create',
    entity: 'warehouse',
    payload: (params) => ({
      ...fields(params, ['code', 'name', 'timezone']),
      warehouse_type: params.warehouseType?.toLowerCase().replace(/^thirdparty$/, 'third_party'),
    }),
  },
  create_location: {
    capability: 'warehouse.location.create',
    entity: 'location',
    payload: (params) => ({
      ...fields(params, [
        'warehouseId',
        'zone',
        'aisle',
        'rack',
        'bin',
        'isPickable',
        'isReceivable',
      ]),
      location_type: params.locationType.toLowerCase().replace(/^crossdock$/, 'cross_dock'),
    }),
  },
  update_warehouse: {
    capability: 'warehouse.update',
    entity: 'warehouse',
    payload: (params) => ({
      warehouse_id: params.warehouseId,
      changes: {
        ...fields(params, ['name', 'timezone', 'isActive']),
        warehouse_type: params.warehouseType?.toLowerCase().replace(/^thirdparty$/, 'third_party'),
        address: params.address
          ? fields(params.address, [
              'street1',
              'street2',
              'city',
              'state',
              'postalCode',
              'country',
              'phone',
            ])
          : undefined,
      },
    }),
  },
  update_location: {
    capability: 'warehouse.location.update',
    entity: 'location',
    payload: (params) => ({
      location_id: params.locationId,
      changes: {
        ...fields(params, [
          'zone',
          'aisle',
          'rack',
          'level',
          'bin',
          'isPickable',
          'isReceivable',
          'isActive',
        ]),
        location_type: params.locationType?.toLowerCase().replace(/^crossdock$/, 'cross_dock'),
        max_weight_kg: isPresent(params.maxWeightKg)
          ? exactAmount(params.maxWeightKg, 'maxWeightKg')
          : undefined,
        max_volume_m3: isPresent(params.maxVolumeM3)
          ? exactAmount(params.maxVolumeM3, 'maxVolumeM3')
          : undefined,
      },
    }),
  },
  create_warehouse_zone: {
    capability: 'warehouse.zone.create',
    entity: 'zone',
    payload: (params) => fields(params, ['warehouseId', 'code', 'name', 'description']),
  },
  update_warehouse_zone: {
    capability: 'warehouse.zone.update',
    entity: 'zone',
    payload: (params) => ({
      zone_id: params.zoneId,
      changes: fields(params, ['name', 'description', 'isActive']),
    }),
  },
  create_warehouse_bin: {
    capability: 'warehouse.bin.create',
    entity: 'bin',
    payload: (params) => ({
      ...fields(params, [
        'warehouseId',
        'code',
        'zone',
        'aisle',
        'rack',
        'shelf',
        'position',
        'binType',
      ]),
      capacity: isPresent(params.capacity) ? exactAmount(params.capacity, 'capacity') : undefined,
    }),
  },
  update_warehouse_bin: {
    capability: 'warehouse.bin.update',
    entity: 'bin',
    payload: (params) => ({
      ...fields(params, [
        'binId',
        'zone',
        'aisle',
        'rack',
        'shelf',
        'position',
        'binType',
        'isActive',
        'clearCapacity',
      ]),
      capacity: isPresent(params.capacity) ? exactAmount(params.capacity, 'capacity') : undefined,
    }),
  },
  adjust_location_inventory: {
    capability: 'warehouse.inventory.adjust',
    entity: 'inventory',
    payload: (params) => ({
      ...fields(params, ['locationId', 'sku', 'lotId', 'reason', 'referenceType', 'referenceId']),
      quantity: exactAmount(params.quantity, 'quantity'),
    }),
  },
  move_location_inventory: {
    capability: 'warehouse.inventory.move',
    entity: 'movement',
    payload: (params) => ({
      ...fields(params, ['fromLocationId', 'toLocationId', 'sku', 'lotId', 'reason']),
      quantity: exactAmount(params.quantity, 'quantity'),
    }),
  },
  adjust_bin_level: {
    capability: 'warehouse.bin.adjust_level',
    entity: 'binLevel',
    payload: (params) => ({
      ...fields(params, ['binId', 'sku', 'reason', 'referenceType', 'referenceId']),
      quantity: exactAmount(params.quantity, 'quantity'),
    }),
  },
  move_between_bins: {
    capability: 'warehouse.bin.move',
    entity: 'movement',
    payload: (params) => ({
      ...fields(params, ['fromBinId', 'toBinId', 'sku', 'reason']),
      quantity: exactAmount(params.quantity, 'quantity'),
    }),
  },
  create_cycle_count: {
    capability: 'warehouse.count.create',
    entity: 'cycleCount',
    payload: (params) => ({
      ...fields(params, ['warehouseId', 'locationId', 'countedBy']),
      scheduled_date: params.scheduledDate && new Date(params.scheduledDate).toISOString(),
      lines: params.lines.map((line) => fields(line, ['sku', 'lotId'])),
    }),
  },
  record_cycle_counts: {
    capability: 'warehouse.count.record',
    entity: 'cycleCount',
    payload: (params) => ({
      cycle_count_id: params.cycleCountId,
      counts: params.counts.map((line) => ({
        ...fields(line, ['sku', 'lotId']),
        counted_quantity: exactQuantity(line.countedQuantity),
      })),
    }),
  },
  start_cycle_count: {
    capability: 'warehouse.count.start',
    entity: 'cycleCount',
    payload: (params) => fields(params, ['cycleCountId']),
  },
  complete_cycle_count: {
    capability: 'warehouse.count.complete',
    entity: 'cycleCount',
    payload: (params) => fields(params, ['cycleCountId']),
  },
  cancel_cycle_count: {
    capability: 'warehouse.count.cancel',
    entity: 'cycleCount',
    payload: (params) => fields(params, ['cycleCountId']),
  },
  start_put_away: {
    capability: 'receiving.put_away.start',
    entity: 'putAway',
    payload: (params) => fields(params, ['putAwayId']),
  },
  create_bill: {
    capability: 'ap.bill.create',
    entity: 'bill',
    payload: (params) => ({
      ...fields(params, [
        'supplierId',
        'purchaseOrderId',
        'dueDate',
        'paymentTerms',
        'referenceNumber',
      ]),
      currency: params.currency?.toUpperCase() ?? null,
      memo: params.notes ?? null,
      items: params.items.map((item) =>
        fields(item, [
          'description',
          'accountCode',
          'quantity',
          'unitPrice',
          'taxRate',
          'poLineId',
        ]),
      ),
    }),
  },
  create_bill_payment: {
    capability: 'ap.payment.create',
    payload: (params) => ({
      ...fields(params, [
        'supplierId',
        'paymentDate',
        'paymentMethod',
        'amount',
        'referenceNumber',
        'bankAccount',
        'checkNumber',
        'memo',
      ]),
      currency: params.currency?.toUpperCase() ?? null,
      allocations: params.allocations.map((line) => fields(line, ['billId', 'amount'])),
    }),
  },
  create_bill_payment_run: {
    capability: 'ap.run.create',
    payload: (params) => fields(params, ['paymentDate', 'paymentMethod', 'billIds', 'notes']),
  },
  cancel_bill: {
    capability: 'ap.bill.cancel',
    entity: 'bill',
    payload: (params) => fields(params, ['billId']),
  },
  dispute_bill: {
    capability: 'ap.bill.dispute',
    entity: 'bill',
    payload: (params) => fields(params, ['billId']),
  },
  void_bill_payment: {
    capability: 'ap.payment.void',
    payload: (params) => fields(params, ['paymentId']),
  },
  approve_bill_payment_run: {
    capability: 'ap.run.approve',
    payload: (params) => fields(params, ['runId']),
  },
  process_bill_payment_run: {
    capability: 'ap.run.process',
    payload: (params) => fields(params, ['runId']),
  },
  cancel_bill_payment_run: {
    capability: 'ap.run.cancel',
    payload: (params) => fields(params, ['runId']),
  },
  approve_bill: {
    capability: 'ap.bill.approve',
    entity: 'bill',
    payload: (params) => fields(params, ['billId', 'overrideReason']),
  },
  resolve_bill_dispute: {
    capability: 'ap.bill.dispute.resolve',
    entity: 'bill',
    payload: (params) => fields(params, ['billId']),
  },
  update_bill: {
    capability: 'ap.bill.update',
    entity: 'bill',
    payload: (params) => ({
      bill_id: params.billId,
      update: fields(params, ['dueDate', 'paymentTerms', 'referenceNumber', 'memo']),
    }),
  },
  add_bill_item: {
    capability: 'ap.bill.item.add',
    entity: 'item',
    payload: (params) => ({
      bill_id: params.billId,
      item: fields(params, [
        'description',
        'accountCode',
        'quantity',
        'unitPrice',
        'taxRate',
        'poLineId',
      ]),
    }),
  },
  remove_bill_item: {
    capability: 'ap.bill.item.remove',
    payload: (params) => fields(params, ['itemId']),
  },
  clear_bill_payment: {
    capability: 'ap.payment.clear',
    payload: (params) => fields(params, ['paymentId']),
  },
  create_invoice: {
    capability: 'invoices.create',
    entity: 'invoice',
    payload: (params) => ({
      ...fields(params, ['customerId', 'orderId', 'currency', 'dueDate', 'notes']),
      items: parseInvoiceItems(params.items).map((item) => ({
        ...fields(item, ['description', 'sku', 'quantity']),
        unit_price: item.unitPriceExact ?? item.unitPrice,
      })),
    }),
  },
  send_invoice: {
    capability: 'invoices.send',
    entity: 'invoice',
    payload: (params) => fields(params, ['invoiceId']),
  },
  void_invoice: {
    capability: 'invoices.void',
    entity: 'invoice',
    payload: (params) => fields(params, ['invoiceId']),
  },
  record_invoice_payment: {
    capability: 'invoices.payment.record',
    entity: 'invoice',
    payload: (params) => ({
      invoice_id: params.invoiceId,
      payment: fields(params, ['amount', 'paymentId', 'paymentMethod', 'reference']),
    }),
  },
  update_invoice: {
    capability: 'invoices.update',
    entity: 'invoice',
    payload: (params) => ({
      invoice_id: params.invoiceId,
      update: fields(params, [
        'dueDate',
        'paymentTerms',
        'billingName',
        'billingEmail',
        'billingAddress',
        'billingCity',
        'billingState',
        'billingPostalCode',
        'billingCountry',
        'discountAmount',
        'discountPercent',
        'taxAmount',
        'taxRate',
        'shippingAmount',
        'poNumber',
        'notes',
        'terms',
        'footer',
      ]),
    }),
  },
  mark_invoice_viewed: {
    capability: 'invoices.mark_viewed',
    entity: 'invoice',
    payload: (params) => fields(params, ['invoiceId']),
  },
  dispute_invoice: {
    capability: 'invoices.dispute',
    entity: 'invoice',
    payload: (params) => fields(params, ['invoiceId']),
  },
  write_off_invoice: {
    capability: 'invoices.write_off',
    entity: 'invoice',
    payload: (params) => fields(params, ['invoiceId']),
  },
  add_invoice_item: {
    capability: 'invoices.item.add',
    entity: 'item',
    payload: (params) => ({
      invoice_id: params.invoiceId,
      item: fields(params, ['sku', 'description', 'quantity', 'unitPrice']),
    }),
  },
  update_invoice_item: {
    capability: 'invoices.item.update',
    entity: 'item',
    payload: (params) => ({
      item_id: params.itemId,
      item: fields(params, ['sku', 'description', 'quantity', 'unitPrice']),
    }),
  },
  remove_invoice_item: {
    capability: 'invoices.item.remove',
    payload: (params) => fields(params, ['itemId']),
  },
  recalculate_invoice: {
    capability: 'invoices.recalculate',
    entity: 'invoice',
    payload: (params) => fields(params, ['invoiceId']),
  },
  create_credit_memo: {
    capability: 'ar.credit_memo.create',
    entity: 'creditMemo',
    payload: (params) => {
      const reason = params.reason.toLowerCase();
      const aliases = {
        return: 'returned_goods',
        returnedgoods: 'returned_goods',
        pricingerror: 'pricing_error',
        billing_error: 'pricing_error',
        servicecredit: 'service_credit',
        goodwill: 'goodwill_adjustment',
      };
      return {
        ...fields(params, ['customerId', 'originalInvoiceId', 'amount', 'notes']),
        reason: Object.hasOwn(aliases, reason) ? aliases[reason] : reason,
      };
    },
  },
  apply_credit_memo: {
    capability: 'ar.credit_memo.apply',
    payload: (params) => fields(params, ['creditMemoId', 'invoiceId', 'amount']),
  },
  void_credit_memo: {
    capability: 'ar.credit_memo.void',
    entity: 'creditMemo',
    payload: (params) => fields(params, ['creditMemoId']),
  },
  create_write_off: {
    capability: 'ar.write_off.create',
    payload: (params) => fields(params, ['invoiceId', 'amount', 'reason', 'notes']),
  },
  reverse_write_off: {
    capability: 'ar.write_off.reverse',
    payload: (params) => fields(params, ['writeOffId']),
  },
  apply_payment_to_invoices: {
    capability: 'ar.payment.apply',
    payload: ({ paymentId, applications }) => ({
      payment_id: paymentId,
      applications: applications.map((line) => fields(line, ['invoiceId', 'amount'])),
    }),
  },
  unapply_invoice_payment: {
    capability: 'ar.payment.unapply',
    payload: (params) => fields(params, ['applicationId']),
  },
  log_collection_activity: {
    capability: 'ar.collection.log',
    entity: 'activity',
    payload: (params) =>
      fields(params, [
        'invoiceId',
        'activityType',
        'dunningLetterType',
        'notes',
        'contactMethod',
        'contactResult',
        'promiseToPayDate',
        'promiseToPayAmount',
      ]),
  },
  update_collection_status: {
    capability: 'ar.collection.status.update',
    payload: (params) => fields(params, ['invoiceId', 'status']),
  },
  send_dunning_letter: {
    capability: 'ar.dunning.send',
    entity: 'activity',
    payload: (params) => fields(params, ['invoiceId', 'letterType']),
  },
  create_journal_entry: {
    capability: 'ledger.journal.draft',
    variant: {
      capability: 'ledger.journal.create_posted',
      matches: (params) => params?.autoPost === true,
    },
    entity: 'journalEntry',
    payload: (params) => {
      if (isPresent(params.currency) !== isPresent(params.exchangeRate)) {
        throw new Error('Currency and exchange rate must be supplied together.');
      }
      return {
        ...fields(params, ['entryDate', 'entryType', 'externalEventId', 'description']),
        lines: params.lines.map((line) => ({
          ...fields(line, ['accountId', 'description']),
          debit_amount: exactAmount(line.debitAmount ?? '0', 'debitAmount'),
          credit_amount: exactAmount(line.creditAmount ?? '0', 'creditAmount'),
        })),
        fx: !isPresent(params.currency)
          ? null
          : {
              currency: params.currency.toUpperCase(),
              rate: exactAmount(params.exchangeRate, 'exchangeRate'),
            },
      };
    },
  },
  set_gl_posting_config: {
    capability: 'ledger.posting_config.set',
    entity: 'config',
    payload: (params) =>
      fields(params, [
        'configName',
        'cashAccountId',
        'accountsReceivableAccountId',
        'inventoryAccountId',
        'accountsPayableAccountId',
        'unearnedRevenueAccountId',
        'salesRevenueAccountId',
        'shippingRevenueAccountId',
        'salesTaxPayableAccountId',
        'goodsReceivedNotInvoicedAccountId',
        'inventoryAdjustmentAccountId',
        'workInProgressAccountId',
        'cogsAccountId',
        'badDebtExpenseAccountId',
        'fxGainLossAccountId',
        'autoPostDepreciation',
        'autoPostRevenueRecognition',
      ]),
  },
  reclose_gl_period: {
    capability: 'ledger.period.reclose',
    payload: (params) => fields(params, ['periodId']),
  },
  create_gl_account: {
    capability: 'ledger.account.create',
    entity: 'account',
    payload: (params) => ({
      ...fields(params, ['accountNumber', 'name', 'description']),
      account_type: params.accountType.toLowerCase(),
      currency: params.currency?.toUpperCase() ?? null,
    }),
  },
  initialize_chart_of_accounts: {
    capability: 'ledger.chart.initialize',
    entity: 'accounts',
    payload: () => ({}),
  },
  void_journal_entry: {
    capability: 'ledger.void',
    entity: 'journalEntry',
    payload: (params) => fields(params, ['journalEntryId']),
  },
  create_gl_period: {
    capability: 'ledger.period.create',
    entity: 'period',
    payload: (params) =>
      fields(params, ['periodName', 'fiscalYear', 'periodNumber', 'startDate', 'endDate']),
  },
  open_gl_period: {
    capability: 'ledger.period.open',
    entity: 'period',
    payload: (params) => fields(params, ['periodId']),
  },
  close_gl_period: {
    capability: 'ledger.period.close',
    entity: 'period',
    payload: (params) => fields(params, ['periodId']),
  },
  lock_gl_period: {
    capability: 'ledger.period.lock',
    entity: 'period',
    payload: (params) => fields(params, ['periodId']),
  },
  reopen_gl_period: {
    capability: 'ledger.period.reopen',
    entity: 'period',
    payload: (params) => fields(params, ['periodId']),
  },
  reverse_journal_entry: {
    capability: 'ledger.reverse',
    entity: 'journalEntry',
    payload: (params) => fields(params, ['journalEntryId', 'reversalDate']),
  },
  revalue_gl: {
    capability: 'ledger.revalue',
    entity: 'revaluation',
    payload: ({ asOfDate, baseCurrency }) => ({
      as_of_date: asOfDate,
      base_currency: baseCurrency?.toUpperCase() ?? null,
    }),
  },
  create_receipt: {
    capability: 'receiving.receipt.create',
    payload: (params) => {
      const type = params.receiptType.toLowerCase();
      const receiptType = {
        po: 'purchase_order',
        purchaseorder: 'purchase_order',
        customer_return: 'return',
      };
      return {
        ...fields(params, ['warehouseId', 'carrier', 'trackingNumber', 'supplierId']),
        receipt_type: Object.hasOwn(receiptType, type) ? receiptType[type] : type,
        reference_type: params.purchaseOrderId ? 'purchase_order' : null,
        reference_id: params.purchaseOrderId ?? null,
        items: (params.items ?? []).map((item) =>
          fields(item, [
            'sku',
            'description',
            'poLineId',
            'expectedQuantity',
            'unitCost',
            'lotNumber',
            'expirationDate',
            'notes',
          ]),
        ),
      };
    },
  },
  create_receipt_from_purchase_order: {
    capability: 'receiving.receipt.create_from_po',
    payload: (params) => fields(params, ['purchaseOrderId', 'warehouseId']),
  },
  receive_receipt_items: {
    capability: 'receiving.items.receive',
    payload: (params) => ({
      ...fields(params, ['receiptId', 'receivingLocationId']),
      items: params.items.map((item) =>
        fields(item, [
          'receiptItemId',
          'quantityReceived',
          'quantityRejected',
          'rejectionReason',
          'lotNumber',
          'serialNumbers',
          'expirationDate',
          'notes',
        ]),
      ),
    }),
  },
  complete_receiving: {
    capability: 'receiving.receipt.complete',
    payload: (params) => fields(params, ['receiptId']),
  },
  create_put_away: {
    capability: 'receiving.put_away.create',
    entity: 'putAway',
    payload: (params) =>
      fields(params, [
        'receiptId',
        'receiptItemId',
        'sku',
        'fromLocationId',
        'toLocationId',
        'quantity',
        'lotId',
        'assignedTo',
        'notes',
      ]),
  },
  complete_put_away: {
    capability: 'receiving.put_away.complete',
    entity: 'putAway',
    payload: (params) => fields(params, ['putAwayId', 'actualLocationId', 'notes']),
  },
  x402_cancel_intent: {
    capability: 'x402.intent.cancel',
    entity: 'intent',
    payload: (params) => ({ intent_id: params.intentId }),
  },
  x402_create_credit_terms: {
    capability: 'a2a.credit_terms.create',
    entity: 'terms',
    payload: (params) => ({
      ...fields(params, ['creditorAgentId', 'debtorAgentId', 'currency', 'minTrustTier']),
      credit_limit: exactValue(params.creditLimit, 'creditLimit'),
      ...(params.paymentTerms !== undefined
        ? { payment_terms: params.paymentTerms.toLowerCase() }
        : {}),
    }),
  },
  x402_charge_credit_terms: {
    capability: 'a2a.credit_terms.charge',
    entity: 'movement',
    payload: (params) => ({
      ...fields(params, ['termsId', 'referenceId', 'notes']),
      amount: exactValue(params.amount, 'amount'),
    }),
  },
  x402_record_credit_terms_payment: {
    capability: 'a2a.credit_terms.payment.record',
    entity: 'movement',
    payload: (params) => ({
      ...fields(params, ['termsId', 'referenceId', 'notes']),
      amount: exactValue(params.amount, 'amount'),
    }),
  },
  update_agent_card: {
    capability: 'agent_cards.update',
    entity: 'agent',
    payload: (params) => ({
      agent_id: params.agentId,
      changes: {
        ...fields(params, [
          'name',
          'description',
          'endpointUrl',
          'endpointProtocol',
          'merchantId',
          'merchantName',
          'businessCategory',
          'maxTransactionAmount',
          'dailyVolumeLimit',
          'requiresKyc',
          'active',
          'metadata',
        ]),
        ...(params.supportedNetworks !== undefined
          ? { supported_networks: params.supportedNetworks.map((v) => v.toLowerCase()) }
          : {}),
        ...(params.supportedAssets !== undefined
          ? { supported_assets: params.supportedAssets.map((v) => v.toLowerCase()) }
          : {}),
        ...(params.skills !== undefined
          ? { a2a_skills: params.skills.map((v) => v.toLowerCase().replace(/^commerce\./, '')) }
          : {}),
        ...(params.trustLevel !== undefined
          ? { trust_level: params.trustLevel.toLowerCase() }
          : {}),
      },
    }),
  },
  suspend_agent_card: {
    capability: 'agent_cards.suspend',
    entity: 'agent',
    payload: (params) => ({ agent_id: params.agentId, reason: params.reason }),
  },
  reactivate_agent_card: {
    capability: 'agent_cards.reactivate',
    entity: 'agent',
    payload: (params) => ({ agent_id: params.agentId }),
  },
  x402_update_purchase_status: {
    capability: 'a2a.purchase.status.update',
    entity: 'purchase',
    payload: (params) => ({
      purchase_id: params.purchaseId,
      status: params.status.toLowerCase(),
    }),
  },
  x402_confirm_delivery: {
    capability: 'a2a.purchase.confirm_delivery',
    entity: 'purchase',
    payload: (params) => fields(params, ['purchaseId', 'signature', 'rating', 'feedback']),
  },
});
