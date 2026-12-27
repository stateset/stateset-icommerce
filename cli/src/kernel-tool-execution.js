import { randomUUID } from 'node:crypto';

import { HOST_CAPABILITY_BY_TOOL, prepareHostEffect } from './kernel-host-catalog.js';
import { executeHostEffect } from './kernel-host-effects.js';
import { repositoryCommands } from './kernel-repository-commands.js';

import { createConfiguredProofApprover } from './kernel-proof-approver.js';

export const KERNEL_CAPABILITY_BY_TOOL = Object.freeze({
  __proto__: null,
  ...HOST_CAPABILITY_BY_TOOL,
  ...Object.fromEntries(
    Object.entries(repositoryCommands).map(([tool, spec]) => [tool, spec.capability]),
  ),
  a2a_create_escrow: 'a2a.escrow.create',
  a2a_dispute_escrow: 'a2a.escrow.dispute',
  a2a_file_dispute: 'a2a.dispute.file',
  a2a_fund_escrow: 'a2a.escrow.fund',
  a2a_refund_escrow: 'a2a.escrow.refund',
  a2a_resolve_dispute: 'a2a.dispute.resolve',
  a2a_submit_evidence: 'a2a.dispute.evidence.submit',
  create_payment: 'payments.create',
  create_refund: 'payments.create_refund',
  complete_refund: 'payments.complete_refund',
  create_inventory_item: 'inventory.item.create',
  reserve_inventory: 'inventory.reserve',
  confirm_reservation: 'inventory.reservation.confirm',
  release_reservation: 'inventory.reservation.release',
  update_order_status: 'orders.transition',
  ship_order: 'orders.ship',
  approve_return: 'returns.transition',
  reject_return: 'returns.transition',
  mark_return_received: 'returns.transition',
  complete_return: 'returns.transition',
  cancel_return: 'returns.transition',
  post_journal_entry: 'ledger.post',
  create_product: 'products.create',
  x402_mark_settled: 'x402.settle',
  complete_checkout: 'checkout.commit',
  a2a_release_escrow: 'a2a.escrow.release',
  // The customer journey: account, cart, pricing, capture, fulfilment and
  // return, so a strict endpoint can run a complete checkout. Operators grant
  // promotion management separately from a shopper's redemption capability.
  create_customer: 'customers.create',
  create_cart: 'carts.create',
  add_cart_item: 'carts.item.add',
  set_cart_shipping_address: 'carts.shipping_address.set',
  set_cart_payment: 'carts.payment_method.set',
  apply_cart_discount: 'carts.coupon.apply',
  calculate_cart_tax: 'carts.tax.calculate',
  complete_payment: 'payments.complete',
  create_shipment: 'shipments.create',
  create_return: 'returns.create',
  add_return_tracking: 'returns.tracking.add',
});

/**
 * Storefront tools that were legacy writes before the customer journey was
 * governed. With trusted kernel configuration present (strict or migration
 * mode) they run as typed kernel commands like every other governed tool.
 * With none configured -- the explicit `--kernel-allow-legacy-writes` posture
 * or the ephemeral demo sandbox -- they keep their legacy handlers instead of
 * failing closed, so governing them removes no capability from a kernel-less
 * deployment. Every tool governed before the storefront journey (payments,
 * refunds, checkout, inventory, orders, returns transitions, ledger, escrow)
 * still refuses apply without a kernel.
 */
export const KERNEL_OPTIONAL_TOOLS = Object.freeze(
  new Set([
    ...Object.keys(repositoryCommands),
    ...Object.keys(HOST_CAPABILITY_BY_TOOL),
    'create_customer',
    'create_cart',
    'add_cart_item',
    'set_cart_shipping_address',
    'set_cart_payment',
    'apply_cart_discount',
    'calculate_cart_tax',
    'complete_payment',
    'create_shipment',
    'create_return',
    'add_return_tracking',
  ]),
);

/**
 * The key a tool's legacy handler returns its entity under. A governed call of
 * the same tool answers with that key too (holding the receipt's result), so a
 * caller reads `create_customer` the same way whether or not a kernel is
 * configured. Only tools whose receipt result is the same kind of entity.
 */
const LEGACY_ENTITY_KEY_BY_TOOL = Object.freeze({
  create_customer: 'customer',
  create_cart: 'cart',
  set_cart_shipping_address: 'cart',
  complete_payment: 'payment',
  complete_refund: 'refund',
  create_shipment: 'shipment',
  create_return: 'return',
  add_return_tracking: 'return',
});

/** serde spellings of the carriers whose strum aliases differ. */
const SHIPPING_CARRIER_ALIASES = Object.freeze({
  fedex: 'fed_ex',
  ontrac: 'on_trac',
  lasership: 'laser_ship',
});
const SHIPPING_METHOD_ALIASES = Object.freeze({ twoday: 'two_day', sameday: 'same_day' });

function optionalDecimalString(value) {
  return value === null || value === undefined ? null : String(value);
}

function normalizedEnum(value, aliases) {
  if (value === null || value === undefined || value === '') return null;
  const lowered = String(value).trim().toLowerCase();
  return aliases[lowered] ?? lowered;
}

function cartAddressPayload(params) {
  return {
    first_name: params.firstName,
    last_name: params.lastName,
    company: params.company ?? null,
    line1: params.line1,
    line2: params.line2 ?? null,
    city: params.city,
    state: params.state ?? null,
    postal_code: params.postalCode,
    country: params.country,
    phone: params.phone ?? null,
    email: params.email ?? null,
  };
}

const RETURN_STATUS_BY_TOOL = Object.freeze({
  approve_return: 'approved',
  reject_return: 'rejected',
  mark_return_received: 'received',
  complete_return: 'completed',
  cancel_return: 'cancelled',
});

function isPlainObject(value) {
  return Boolean(value && typeof value === 'object' && !Array.isArray(value));
}

function payloadFor(toolName, params, issuedAt = new Date(), actorAddress = null) {
  if (Object.hasOwn(repositoryCommands, toolName))
    return repositoryCommands[toolName].payload(params);
  switch (toolName) {
    case 'create_inventory_item':
      return {
        sku: params.sku,
        name: params.name,
        description: params.description || null,
        unit_of_measure: params.unitOfMeasure || null,
        initial_quantity:
          params.initialQuantity === null || params.initialQuantity === undefined
            ? null
            : String(params.initialQuantity),
        location_id: params.locationId ?? null,
        reorder_point:
          params.reorderPoint === null || params.reorderPoint === undefined
            ? null
            : String(params.reorderPoint),
        safety_stock:
          params.safetyStock === null || params.safetyStock === undefined
            ? null
            : String(params.safetyStock),
      };
    case 'create_product':
      return {
        name: params.name,
        slug: null,
        description: params.description || null,
        product_type: null,
        attributes: null,
        seo: null,
        variants: (params.variants || []).map((variant, index) => ({
          sku: variant.sku,
          name: variant.name || null,
          price: String(variant.price),
          compare_at_price:
            variant.compareAtPrice === null || variant.compareAtPrice === undefined
              ? null
              : String(variant.compareAtPrice),
          cost: null,
          barcode: null,
          weight: null,
          weight_unit: null,
          options: null,
          is_default: index === 0,
        })),
      };
    case 'create_payment':
      return {
        order_id: params.orderId || null,
        amount: String(params.amount),
        currency: params.currency || 'USD',
        payment_method: params.method || 'credit_card',
        idempotency_key: params.idempotencyKey || null,
      };
    case 'create_refund':
      return {
        payment_id: params.paymentId,
        amount:
          params.amount === null || params.amount === undefined ? null : String(params.amount),
        reason: params.reason || null,
        idempotency_key: params.idempotencyKey || null,
      };
    case 'complete_refund':
      return { refund_id: params.refundId };
    case 'reserve_inventory':
      return {
        sku: params.sku,
        location_id: params.locationId ?? null,
        quantity: String(params.quantity),
        reference_type: params.referenceType,
        reference_id: params.referenceId,
        expires_in_seconds: params.expiresInSeconds ?? null,
      };
    case 'confirm_reservation':
      return {
        reservation_id: params.reservationId,
        quantity:
          params.quantity === null || params.quantity === undefined
            ? null
            : String(params.quantity),
      };
    case 'release_reservation':
      return { reservation_id: params.reservationId };
    case 'update_order_status':
      return {
        order_id: params.orderId,
        status: params.status,
        // An order's payment status is derived from its payments and refunds;
        // the kernel rejects a command that declares one
        // (`commerce.payment_status_derived`), so none is ever forwarded.
        payment_status: null,
      };
    case 'ship_order':
      return {
        order_id: params.orderId,
        tracking_number: params.trackingNumber || null,
        lines:
          Array.isArray(params.lines) && params.lines.length > 0
            ? params.lines.map((line) => ({
                order_item_id: line.order_item_id || line.orderItemId,
                quantity: line.quantity,
              }))
            : null,
      };
    case 'approve_return':
    case 'reject_return':
    case 'mark_return_received':
    case 'complete_return':
    case 'cancel_return':
      return { return_id: params.returnId, status: RETURN_STATUS_BY_TOOL[toolName] };
    case 'post_journal_entry':
      return { journal_entry_id: params.journalEntryId, posted_by: actorAddress };
    case 'x402_mark_settled':
      return {
        intent_id: params.intentId,
        tx_hash: params.txHash,
        block_number: params.blockNumber,
      };
    case 'complete_checkout':
      return { cart_id: params.cartId };
    case 'a2a_create_escrow': {
      const network = params.network || 'set_chain';
      const asset =
        params.asset ||
        (network.startsWith('bitcoin') ? 'BTC' : network.startsWith('zcash') ? 'ZEC' : 'USDC');
      const expiresInHours = params.expiresInHours ?? 72;
      const expiresAt = new Date(issuedAt.getTime() + expiresInHours * 60 * 60 * 1000);
      const releaseConditions = (params.conditions || []).map((condition) => {
        if (condition.type === 'seller_fulfilled') {
          return {
            type: condition.type,
            quoteId: condition.quoteId || params.quoteId || null,
          };
        }
        if (condition.type === 'buyer_confirmed' || condition.type === 'milestone') {
          return { ...condition, completed: false };
        }
        return { ...condition };
      });
      return {
        quote_id: params.quoteId || null,
        payment_id: params.paymentId || null,
        buyer_address: params.buyerAddress,
        seller_address: params.sellerAddress,
        amount: String(params.amount),
        asset,
        network,
        release_conditions: releaseConditions,
        expires_at: expiresAt.toISOString(),
        auto_release_after: null,
        metadata: params.metadata || null,
      };
    }
    case 'a2a_fund_escrow':
      return { escrow_id: params.escrowId };
    case 'a2a_dispute_escrow':
      return {
        escrow_id: params.escrowId,
        reason: params.reason,
        category: params.category || null,
      };
    case 'a2a_file_dispute':
      return {
        escrow_id: params.escrowId,
        claimant_address: actorAddress,
        reason: params.reason,
        category: params.category || 'other',
        evidence_deadline: new Date(issuedAt.getTime() + 7 * 24 * 60 * 60 * 1000).toISOString(),
        review_deadline: new Date(issuedAt.getTime() + 14 * 24 * 60 * 60 * 1000).toISOString(),
        metadata: null,
      };
    case 'a2a_submit_evidence':
      return {
        dispute_id: params.disputeId,
        submitted_by: actorAddress,
        evidence_type: params.evidenceType,
        title: params.title,
        description: params.description || null,
        content: params.content,
      };
    case 'a2a_resolve_dispute':
      return {
        dispute_id: params.disputeId,
        resolution_type: params.resolutionType,
        buyer_amount:
          params.buyerAmount === null || params.buyerAmount === undefined
            ? null
            : String(params.buyerAmount),
        seller_amount:
          params.sellerAmount === null || params.sellerAmount === undefined
            ? null
            : String(params.sellerAmount),
        note: params.note || null,
      };
    case 'a2a_release_escrow':
      return { escrow_id: params.escrowId };
    case 'create_customer':
      return {
        email: params.email,
        first_name: params.firstName,
        last_name: params.lastName,
        phone: params.phone ?? null,
        accepts_marketing: params.acceptsMarketing ?? null,
        tags: null,
        metadata: null,
      };
    case 'create_cart':
      return {
        customer_id: params.customerId ?? null,
        customer_email: params.customerEmail ?? null,
        customer_name: params.customerName ?? null,
        currency: params.currency ? String(params.currency).toUpperCase() : null,
        items: null,
        shipping_address: null,
        billing_address: null,
        notes: null,
        metadata: null,
        expires_in_minutes: params.expiresInMinutes ?? null,
      };
    case 'add_cart_item':
      return {
        cart_id: params.cartId,
        item: {
          product_id: null,
          variant_id: null,
          sku: params.sku,
          name: params.name,
          description: params.description ?? null,
          image_url: params.imageUrl ?? null,
          quantity: params.quantity,
          unit_price: String(params.unitPrice),
          original_price: null,
          weight: null,
          requires_shipping: null,
          metadata: null,
        },
      };
    case 'set_cart_shipping_address':
      return { cart_id: params.cartId, address: cartAddressPayload(params) };
    case 'set_cart_payment':
      return {
        cart_id: params.cartId,
        payment: {
          payment_method: params.paymentMethod,
          payment_token: params.paymentToken ?? null,
          billing_address: null,
        },
      };
    case 'apply_cart_discount':
      return { cart_id: params.cartId, coupon_code: params.couponCode };
    case 'calculate_cart_tax':
      return { cart_id: params.cartId };
    case 'complete_payment':
      return { payment_id: params.paymentId };
    case 'create_shipment':
      return {
        order_id: params.orderId,
        carrier: normalizedEnum(params.carrier, SHIPPING_CARRIER_ALIASES),
        shipping_method: normalizedEnum(
          params.shippingMethod ?? params.service,
          SHIPPING_METHOD_ALIASES,
        ),
        tracking_number: params.trackingNumber ?? null,
        recipient_name: params.recipientName,
        recipient_email: params.recipientEmail ?? null,
        recipient_phone: params.recipientPhone ?? null,
        shipping_address: params.shippingAddress,
        weight_kg: null,
        dimensions: null,
        shipping_cost: optionalDecimalString(params.shippingCost),
        insurance_amount: null,
        signature_required: null,
        estimated_delivery: null,
        notes: null,
        items:
          params.items?.map((item) => ({
            order_item_id: item.orderItemId ?? null,
            product_id: item.productId ?? null,
            sku: item.sku,
            name: item.name,
            quantity: item.quantity,
          })) ?? null,
      };
    case 'create_return':
      return {
        order_id: params.orderId,
        reason: params.reason,
        reason_details: params.reasonDetails ?? null,
        idempotency_key: null,
        items: (params.items || []).map((item) => ({
          order_item_id: item.orderItemId,
          quantity: item.quantity,
          condition: null,
        })),
        notes: null,
      };
    case 'add_return_tracking':
      return { return_id: params.returnId, tracking_number: params.trackingNumber };
    case 'a2a_refund_escrow':
      return { escrow_id: params.escrowId, reason: params.reason || null };
    default:
      return null;
  }
}

function normalizePrincipal(principal) {
  if (!isPlainObject(principal)) {
    throw new Error('Kernel execution requires a trusted principal configuration.');
  }
  return {
    id: principal.id,
    kind: principal.kind || 'agent',
    tenant_id: principal.tenant_id || principal.tenantId || null,
    delegated_by: principal.delegated_by || principal.delegatedBy || null,
    capabilities: Array.from(new Set((principal.capabilities || []).map(String))),
  };
}

/**
 * Meta-orchestrator tools that never mutate commerce tables directly; every
 * nested step they invoke is dispatched back through `executeGovernedTool`
 * under the exact same strict kernel configuration and policy.
 */
export const KERNEL_GOVERNED_COMPOSITE_TOOLS = Object.freeze([
  'agentic_execute_plan',
  'agentic_replay_mutation',
]);

export function kernelCapabilityForCall(tool, params) {
  const variant = repositoryCommands[tool]?.variant;
  return variant?.matches(params) ? variant.capability : KERNEL_CAPABILITY_BY_TOOL[tool];
}

/** Build an executor whose policy and identity are closed over host config. */
export function createKernelToolExecutor({
  commerce,
  kernel,
  allowApply,
  agentConfig = null,
  getToolContext,
  getToolDefinition,
}) {
  const kernelConfig = isPlainObject(kernel) ? kernel : null;
  if (kernelConfig?.approver && kernelConfig.approval) {
    throw new Error('kernel.approval and kernel.approver are alternatives; configure one.');
  }
  // An operator's approver file, bound to this store.
  const configuredApproval = kernelConfig?.approver
    ? createConfiguredProofApprover({ config: kernelConfig.approver, commerce })
    : null;
  return async (toolName, params = {}, executionOptions = {}) => {
    const issuedAt = new Date();
    const commandType = kernelCapabilityForCall(toolName, params);
    const replayOf = executionOptions.replayOf;
    if (replayOf && (!kernelConfig || !commandType)) {
      throw new Error('Replaying a kernel receipt requires the original governed command.');
    }
    if (!commandType) {
      if (KERNEL_GOVERNED_COMPOSITE_TOOLS.includes(toolName)) {
        return null;
      }
      if (
        kernelConfig &&
        kernelConfig.strict !== false &&
        allowApply &&
        executionOptions.requireGoverned
      ) {
        throw new Error(
          `Tool '${toolName}' is a write mutation outside the governed kernel catalog. ` +
            'Add a typed kernel command or explicitly set kernel.strict=false for legacy migration.',
        );
      }
      return null;
    }
    if (!kernelConfig) {
      if (!allowApply || executionOptions.forcePreview || KERNEL_OPTIONAL_TOOLS.has(toolName))
        return null;
      throw new Error(
        `Tool '${toolName}' is a governed mutation and apply mode requires trusted kernel configuration.`,
      );
    }
    const actorAddress =
      agentConfig?.walletAddress ||
      kernelConfig.actorAddress ||
      kernelConfig.actor_address ||
      kernelConfig.principal?.id ||
      null;
    const prepared = Object.hasOwn(HOST_CAPABILITY_BY_TOOL, toolName)
      ? await prepareHostEffect(toolName, params, {
          kernel: kernelConfig,
          toolDef: getToolDefinition(toolName),
          toolContext: getToolContext(),
        })
      : null;
    const payload = prepared
      ? prepared.publicIntent
      : payloadFor(
          toolName,
          params,
          issuedAt,
          toolName === 'post_journal_entry' ? kernelConfig.principal?.id : actorAddress,
        );
    if (!payload) {
      throw new Error(`Governed tool '${toolName}' does not define a typed command payload.`);
    }
    if (
      kernelConfig.strict !== false &&
      toolName === 'create_inventory_item' &&
      [params.initialQuantity, params.reorderPoint, params.safetyStock].some(
        (value) => value !== null && value !== undefined && typeof value !== 'string',
      )
    ) {
      throw new Error(
        'Strict kernel inventory creation requires quantities as exact decimal strings.',
      );
    }
    if (
      kernelConfig.strict !== false &&
      toolName === 'create_product' &&
      (params.variants || []).some(
        (variant) =>
          typeof variant.price !== 'string' ||
          (variant.compareAtPrice !== null &&
            variant.compareAtPrice !== undefined &&
            typeof variant.compareAtPrice !== 'string'),
      )
    ) {
      throw new Error(
        'Strict kernel product creation requires variant prices as exact decimal strings.',
      );
    }
    if (
      kernelConfig.strict !== false &&
      toolName === 'add_cart_item' &&
      typeof params.unitPrice !== 'string'
    ) {
      throw new Error('Strict kernel cart items require unitPrice as an exact decimal string.');
    }
    if (
      kernelConfig.strict !== false &&
      toolName === 'a2a_create_escrow' &&
      typeof params.amount !== 'string'
    ) {
      throw new Error('Strict kernel escrow creation requires amount as an exact decimal string.');
    }
    if (
      kernelConfig.strict !== false &&
      toolName === 'a2a_resolve_dispute' &&
      params.resolutionType === 'partial_refund'
    ) {
      throw new Error(
        'Strict kernel mode replaces partial_refund with split; provide exact buyerAmount and sellerAmount allocations.',
      );
    }
    if (
      kernelConfig.strict !== false &&
      toolName === 'a2a_resolve_dispute' &&
      params.resolutionType === 'split' &&
      (typeof params.buyerAmount !== 'string' || typeof params.sellerAmount !== 'string')
    ) {
      throw new Error(
        'Strict kernel split resolution requires buyerAmount and sellerAmount as exact decimal strings.',
      );
    }
    if (!prepared && typeof commerce.executeKernelCommand !== 'function') {
      throw new Error(
        'The installed @stateset/embedded build does not expose executeKernelCommand; upgrade the native binding.',
      );
    }
    if (!isPlainObject(kernelConfig.policy)) {
      throw new Error('kernel.policy must be trusted host policy configuration.');
    }
    const storeId = kernelConfig.storeId || kernelConfig.store_id;
    if (!storeId) throw new Error('kernel.storeId is required.');

    const clientKey = executionOptions.idempotencyKey;
    const applying =
      allowApply && !executionOptions.forcePreview && !prepared?.previewOnly && !replayOf;
    if (prepared && applying && !clientKey && !params.idempotencyKey) {
      throw new Error(
        "Provide a stable idempotency key for this host effect using MCP _meta['stateset.com/idempotency-key'] or the SDK idempotencyKey execution option",
      );
    }
    if (
      clientKey !== undefined &&
      (typeof clientKey !== 'string' ||
        !clientKey.trim() ||
        clientKey.length > 255 ||
        (params.idempotencyKey !== undefined && params.idempotencyKey !== clientKey))
    ) {
      throw new Error('Invalid or conflicting idempotency key');
    }
    const command = {
      contract_version: '1.0',
      command_id: randomUUID(),
      idempotency_key:
        replayOf?.idempotency_key ||
        executionOptions.idempotencyKey ||
        params.idempotencyKey ||
        randomUUID(),
      command_type: commandType,
      principal: normalizePrincipal(kernelConfig.principal),
      store_id: String(storeId),
      correlation_id: executionOptions.correlationId || null,
      causation_id: executionOptions.causationId || null,
      expected_version: executionOptions.expectedVersion ?? null,
      policy_version: kernelConfig.policy.version || null,
      approval: null,
      authority: null,
      mandate: null,
      commitment: null,
      deadline: executionOptions.deadline || null,
      trace_id: executionOptions.traceId || null,
      mode: applying ? 'apply' : 'preview',
      payload,
      issued_at: issuedAt.toISOString(),
    };
    const mandateSource = executionOptions.mandate ?? kernelConfig.mandate;
    command.mandate =
      typeof mandateSource === 'function' ? await mandateSource(command) : mandateSource || null;
    const commitmentSource = executionOptions.commitment ?? kernelConfig.commitment;
    command.commitment =
      typeof commitmentSource === 'function'
        ? await commitmentSource(command)
        : commitmentSource || null;
    const approvalSource = executionOptions.approval ?? kernelConfig.approval ?? configuredApproval;
    command.approval =
      typeof approvalSource === 'function' ? await approvalSource(command) : approvalSource || null;
    // Why an approver did or did not vouch, when it can say.
    const approvalDecision =
      typeof approvalSource?.outcomeFor === 'function'
        ? approvalSource.outcomeFor(command.command_id)
        : null;
    const authoritySource = executionOptions.authorize ?? kernelConfig.authorize;
    command.authority =
      typeof authoritySource === 'function'
        ? await authoritySource(command)
        : executionOptions.authority || null;

    if (prepared) {
      const result = await executeHostEffect({
        commerce,
        command,
        policy: kernelConfig.policy,
        prepared,
        replayOf,
      });
      if (approvalDecision) result.approvalDecision = approvalDecision;
      return result;
    }
    const wire = await commerce.executeKernelCommand(command, kernelConfig.policy);
    const { one_time_token: pairingToken, ...receipt } = wire;

    if (
      replayOf &&
      (receipt?.status !== 'succeeded' ||
        receipt.receipt_id !== replayOf.receipt_id ||
        receipt.audit_hash !== replayOf.audit_hash)
    ) {
      throw new Error(
        'The recorded command does not match a sealed successful receipt in this store.',
      );
    }
    // Copies, not aliases of `receipt.result`: replay/audit compaction treats a
    // second reference to the same object as a cycle and truncates it, which
    // left callers of `executeTool` with `result: '[truncated]'`.
    const copyResult = () =>
      receipt?.result === undefined || receipt?.result === null
        ? null
        : structuredClone(receipt.result);
    const response = {
      success: receipt?.status === 'succeeded' || receipt?.status === 'previewed',
      kernel: true,
      commandType,
      preview: receipt?.status === 'previewed',
      receipt,
      result: copyResult(),
      ...(approvalDecision ? { approvalDecision } : {}),
    };
    if (toolName === 'pair_print_station' && receipt.status === 'succeeded' && pairingToken)
      response.token = pairingToken;
    const entityKey = repositoryCommands[toolName]?.entity ?? LEGACY_ENTITY_KEY_BY_TOOL[toolName];
    if (entityKey && receipt?.status === 'succeeded' && response.result !== null) {
      response[entityKey] = copyResult();
    }
    if (toolName === 'create_order' && response.order) {
      if (response.order.order_number !== undefined && response.order.orderNumber === undefined) {
        response.order.orderNumber = response.order.order_number;
      }
      if (response.order.total_amount !== undefined) {
        if (response.order.totalAmountExact === undefined) {
          response.order.totalAmountExact = String(response.order.total_amount);
        }
        if (response.order.totalAmount === undefined) {
          response.order.totalAmount = String(response.order.total_amount);
        }
      }
    }
    if (toolName === 'skip_billing_cycle' && response.subscription) {
      response.nextBillingDate = response.subscription.next_billing_date;
    }
    if (toolName === 'convert_wishlist_to_cart' && response.conversion) {
      const { cart_id, items_added, items_unavailable, removed_from_wishlist } =
        response.conversion;
      response.cartId = cart_id;
      response.itemsAdded = items_added;
      response.itemsUnavailable = items_unavailable.map(({ product_id, variant_id, reason }) => ({
        productId: product_id,
        variantId: variant_id,
        reason,
      }));
      response.removedFromWishlist = removed_from_wishlist;
    }
    if (toolName === 'initialize_chart_of_accounts' && response.accounts) {
      response.count = response.accounts.length;
    }
    if (toolName === 'adjust_inventory' && receipt?.status === 'succeeded') {
      const { sku, total_on_hand: totalOnHand, total_available: totalAvailable } = receipt.result;
      response.stock = { sku, totalOnHand, totalAvailable };
    }
    if (toolName === 'unapply_invoice_payment' && receipt?.status === 'succeeded') {
      response.result = { unapplied: true };
    }
    return response;
  };
}
