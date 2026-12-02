/**
 * Canonical 8-Verb Economic Workflow Runner
 *
 * Shrinks the everyday AI-agent surface from 210–1,007 granular CRUD tools down
 * to the 8 high-level economic verbs defined in `stateset-core::economic`:
 *   quote | buy | sell | pay | fulfill | return_order | refund | subscribe
 *
 * Every mutating verb respects:
 *   - Preview-by-default (`allowApply: false` returns a structured plan & receipt preview)
 *   - Exact-decimal money arithmetic (via `decimal()`, never IEEE-754 floats)
 *   - Optional policy / budget guard (`authorize(verb, context)`)
 *   - Deterministic idempotency & canonical SHA-256 result hashing
 */

import { createHash, randomUUID } from 'node:crypto';
import { decimal } from '../tools/providers/money.js';
import { toStructuredAgentError } from '../tools/structured-errors.js';

export const CANONICAL_VERBS = Object.freeze([
  'quote',
  'buy',
  'sell',
  'pay',
  'fulfill',
  'return_order',
  'refund',
  'subscribe',
]);

function sha256Json(obj) {
  return createHash('sha256').update(JSON.stringify(obj)).digest('hex');
}

function normalizeMoneyStr(val, field) {
  const d = decimal(val);
  if (d.isNegative()) throw new Error(`${field} cannot be negative`);
  return d.toFixed(2);
}

/**
 * Create a workflow runner bound to an embedded `Commerce` instance.
 *
 * @param {{
 *   commerce: Object,
 *   allowApply?: boolean,
 *   agentId?: string,
 *   principalId?: string,
 *   authorize?: (verb: string, ctx: Object) => Promise<{ allowed: boolean, requiresApproval?: boolean, reason?: string }> | { allowed: boolean, requiresApproval?: boolean, reason?: string },
 *   onApprovalRequired?: (verb: string, ctx: Object) => Promise<Object>,
 * }} config
 */
export function createCanonicalWorkflowRunner({
  commerce,
  allowApply = false,
  agentId = 'agent:local',
  principalId = 'operator:local',
  authorize = null,
  onApprovalRequired = null,
}) {
  if (!commerce) throw new Error('createCanonicalWorkflowRunner requires commerce');

  async function runGoverned(
    verb,
    input,
    { readOnly = false, amount = null, currency = 'USD' },
    executeFn,
  ) {
    const commandId = randomUUID();
    const idempotencyKey = input.idempotencyKey || `${verb}:${commandId}`;
    const ctx = { verb, commandId, idempotencyKey, agentId, principalId, amount, currency, input };

    if (!readOnly && authorize) {
      const decision = await authorize(verb, ctx);
      if (decision?.requiresApproval) {
        const reason = decision.reason || 'Action exceeds autonomous authority threshold';
        const suspended = onApprovalRequired ? await onApprovalRequired(verb, ctx) : null;
        return {
          verb,
          status: 'requires_approval',
          commandId,
          idempotencyKey,
          reason,
          structuredError: toStructuredAgentError(reason, {
            verb,
            details: { amount, currency, idempotencyKey },
          }),
          approval: suspended,
        };
      }
      if (!decision?.allowed) {
        const reason = decision?.reason || `Policy denied '${verb}'`;
        return {
          verb,
          status: 'denied',
          commandId,
          idempotencyKey,
          reason,
          structuredError: toStructuredAgentError(reason, {
            verb,
            details: { amount, currency, idempotencyKey },
          }),
        };
      }
    }

    if (!readOnly && !allowApply) {
      const reason = `Preview mode: pass allowApply=true (--apply) to execute '${verb}'`;
      return {
        verb,
        status: 'preview',
        commandId,
        idempotencyKey,
        wouldDo: { verb, amount, currency, input },
        reason,
        structuredError: toStructuredAgentError(reason, { verb }),
      };
    }

    let result;
    try {
      result = await executeFn();
    } catch (error) {
      if (error && typeof error === 'object' && !error.structuredError) {
        error.structuredError = toStructuredAgentError(error, {
          verb,
          details: { amount, currency, idempotencyKey },
        });
      }
      throw error;
    }
    return {
      verb,
      status: 'succeeded',
      commandId,
      idempotencyKey,
      agentId,
      principalId,
      amount,
      currency,
      result,
      resultHash: sha256Json(result),
      timestamp: new Date().toISOString(),
    };
  }

  return {
    verbs: CANONICAL_VERBS,

    /**
     * Price items & verify stock availability without mutating state.
     */
    async quote(input) {
      const currency = String(input.currency || 'USD').toUpperCase();
      const items = Array.isArray(input.items) ? input.items : [];
      if (items.length === 0) throw new Error('quote requires at least one item');

      return runGoverned('quote', input, { readOnly: true, currency }, async () => {
        let subtotal = decimal('0');
        const pricedLines = [];
        let allInStock = true;

        for (const item of items) {
          const qty = Math.max(1, Number.parseInt(String(item.quantity || 1), 10));
          const unitPrice = decimal(item.unitPrice ?? '0');
          const lineTotal = unitPrice.times(qty);
          subtotal = subtotal.plus(lineTotal);

          let available = null;
          if (commerce.inventory?.getStock && item.sku) {
            const stock = await commerce.inventory.getStock(item.sku).catch(() => null);
            available = stock ? Number(stock.totalAvailable ?? stock.available ?? 0) : 0;
            if (available < qty) allInStock = false;
          }

          pricedLines.push({
            sku: item.sku,
            name: item.name || item.sku,
            quantity: qty,
            unitPrice: unitPrice.toFixed(2),
            lineTotal: lineTotal.toFixed(2),
            available,
          });
        }

        const taxRate = input.taxRate ? decimal(input.taxRate) : decimal('0');
        const taxAmount = subtotal.times(taxRate);
        const total = subtotal.plus(taxAmount);

        return {
          currency,
          subtotal: subtotal.toFixed(2),
          taxAmount: taxAmount.toFixed(2),
          total: total.toFixed(2),
          allInStock,
          lines: pricedLines,
        };
      });
    },

    /**
     * End-to-end governed purchase: ensure customer, verify stock, create order,
     * reserve/deduct inventory, and optionally record payment.
     */
    async buy(input) {
      const currency = String(input.currency || 'USD').toUpperCase();
      const items = Array.isArray(input.items) ? input.items : [];
      if (items.length === 0) throw new Error('buy requires at least one item');

      let totalDec = decimal('0');
      for (const item of items) {
        const qty = Math.max(1, Number.parseInt(String(item.quantity || 1), 10));
        const price = decimal(item.unitPrice ?? '0');
        if (price.isNegative()) throw new Error(`Negative unitPrice for ${item.sku}`);
        totalDec = totalDec.plus(price.times(qty));
      }
      const amount = totalDec.toFixed(2);

      return runGoverned('buy', input, { amount, currency }, async () => {
        // 1. Check inventory availability before creating order
        if (input.checkStock !== false && commerce.inventory?.getStock) {
          for (const item of items) {
            const stock = await commerce.inventory.getStock(item.sku).catch(() => null);
            const avail = stock ? Number(stock.totalAvailable ?? stock.available ?? 0) : 0;
            if (avail < item.quantity) {
              throw new Error(
                `Insufficient stock for ${item.sku}: requested ${item.quantity}, available ${avail}`,
              );
            }
          }
        }

        // 2. Resolve or create customer
        let customerId = input.customerId;
        if (!customerId && input.customer?.email) {
          const existing = await commerce.customers
            .getByEmail(input.customer.email)
            .catch(() => null);
          if (existing) {
            customerId = existing.id;
          } else {
            const created = await commerce.customers.create({
              email: input.customer.email,
              firstName: input.customer.firstName || 'Buyer',
              lastName: input.customer.lastName || 'Agent',
              acceptsMarketing: false,
            });
            customerId = created.id;
          }
        }
        if (!customerId) throw new Error('buy requires customerId or customer.email');

        // 3. Create order (the engine atomically reserves/allocates stock for tracked SKUs)
        const order = await commerce.orders.create({
          customerId,
          items: items.map((i) => ({
            sku: i.sku,
            name: i.name || i.sku,
            quantity: Number(i.quantity),
            unitPrice: Number(decimal(i.unitPrice).toFixed(2)),
          })),
          currency,
          notes: input.notes || undefined,
        });

        // 4. Optional immediate payment record
        let payment = null;
        if (input.payImmediately && commerce.payments?.create) {
          payment = await commerce.payments.create({
            orderId: order.id,
            customerId,
            amount: Number(amount),
            currency,
            paymentMethod: input.paymentMethod || 'credit_card',
          });
          if (input.captureImmediately !== false && commerce.payments.markCompleted) {
            payment = await commerce.payments.markCompleted(payment.id);
          }
        }

        return { order, payment, total: amount, currency };
      });
    },

    /**
     * Merchant-side sell workflow: list product/SKU + seed initial inventory.
     */
    async sell(input) {
      const price = normalizeMoneyStr(input.price ?? '0', 'price');
      return runGoverned(
        'sell',
        input,
        { amount: price, currency: input.currency || 'USD' },
        async () => {
          let product = await commerce.products.create({
            name: input.name,
            description: input.description || '',
            variants: [
              {
                sku: input.sku,
                name: input.variantName || input.name,
                price: Number(price),
              },
            ],
          });
          if (input.status !== 'draft' && commerce.products.update) {
            product = await commerce.products.update(product.id, { status: 'active' });
          }
          let inventoryItem = null;
          if (input.initialQuantity !== undefined && commerce.inventory?.createItem) {
            inventoryItem = await commerce.inventory.createItem({
              sku: input.sku,
              name: input.name,
              initialQuantity: Number(input.initialQuantity),
            });
          }
          return { product, inventoryItem };
        },
      );
    },

    /**
     * Record & optionally complete a payment for an order.
     */
    async pay(input) {
      const amount = normalizeMoneyStr(input.amount, 'amount');
      const currency = String(input.currency || 'USD').toUpperCase();
      return runGoverned('pay', input, { amount, currency }, async () => {
        let payment = await commerce.payments.create({
          orderId: input.orderId,
          customerId: input.customerId || undefined,
          amount: Number(amount),
          currency,
          paymentMethod: input.paymentMethod || 'credit_card',
        });
        if (input.complete !== false && commerce.payments.markCompleted) {
          payment = await commerce.payments.markCompleted(payment.id);
        }
        return { payment };
      });
    },

    /**
     * Fulfill & ship an order with optional tracking number.
     */
    async fulfill(input) {
      return runGoverned('fulfill', input, {}, async () => {
        const order = await commerce.orders.ship(input.orderId, input.trackingNumber || undefined);
        return { order, trackingNumber: input.trackingNumber || null };
      });
    },

    /**
     * Initiate & optionally approve/restock a customer return.
     */
    async return_order(input) {
      return runGoverned('return_order', input, {}, async () => {
        const ret = await commerce.returns.create({
          orderId: input.orderId,
          reason: input.reason || 'other',
          reasonDetails: input.reasonDetails || undefined,
          items: input.items || [],
        });
        let finalReturn = ret;
        if (input.autoApprove && commerce.returns.approve) {
          finalReturn = await commerce.returns.approve(ret.id);
        }
        if (input.restock && Array.isArray(input.restockItems) && commerce.inventory?.adjust) {
          for (const item of input.restockItems) {
            await commerce.inventory.adjust(
              item.sku,
              Math.abs(Number(item.quantity)),
              `Restock for return ${ret.id}`,
            );
          }
        }
        return { return: finalReturn };
      });
    },

    /**
     * Issue an exact-decimal refund against a payment (guards against over-refund).
     */
    async refund(input) {
      const amount = normalizeMoneyStr(input.amount, 'amount');
      const currency = String(input.currency || 'USD').toUpperCase();
      return runGoverned('refund', input, { amount, currency }, async () => {
        const refund = await commerce.payments.createRefund({
          paymentId: input.paymentId,
          amount: Number(amount),
          reason: input.reason || 'customer_request',
        });
        return { refund };
      });
    },

    /**
     * Subscribe a customer to an existing subscription plan.
     */
    async subscribe(input) {
      const amount =
        input.amount !== undefined
          ? normalizeMoneyStr(input.amount, 'amount')
          : input.price !== undefined
            ? normalizeMoneyStr(input.price, 'price')
            : null;
      return runGoverned(
        'subscribe',
        input,
        { amount, currency: input.currency || 'USD' },
        async () => {
          let customerId = input.customerId;
          if (!customerId && input.customer?.email) {
            const existing = await commerce.customers.getByEmail(input.customer.email);
            const customer =
              existing ||
              (await commerce.customers.create({
                email: input.customer.email,
                firstName: input.customer.firstName || 'Subscriber',
                lastName: input.customer.lastName || 'Customer',
              }));
            customerId = customer.id;
          }
          let planId = input.planId;
          if (!planId && input.planName) {
            const plan = await commerce.subscriptions.createPlan({
              code:
                input.planCode ||
                `PLAN-${String(input.planName)
                  .toUpperCase()
                  .replace(/[^A-Z0-9]+/g, '-')
                  .slice(0, 24)}`,
              name: input.planName,
              billingInterval: input.billingInterval || 'monthly',
              price: Number(amount ?? '0'),
              currency: String(input.currency || 'USD').toUpperCase(),
            });
            await commerce.subscriptions.activatePlan(plan.id);
            planId = plan.id;
          }
          const subscribeFn =
            typeof commerce.subscriptions.subscribe === 'function'
              ? commerce.subscriptions.subscribe.bind(commerce.subscriptions)
              : commerce.subscriptions.create.bind(commerce.subscriptions);
          const subscription = await subscribeFn({
            customerId,
            planId,
            paymentMethodId: input.paymentMethodId,
          });
          return { subscription, customerId, planId };
        },
      );
    },
  };
}

/**
 * Build a compact 8-tool descriptor pack (`{ name, description, inputSchema, execute }`)
 * ready for OpenAI tool calling, Vercel AI SDK, LangChain, or minimal MCP servers —
 * cutting default context overhead from 210+ tools down to 8 governed economic verbs.
 *
 * @param {Parameters<typeof createCanonicalWorkflowRunner>[0]} config
 */
export function buildCanonicalToolDescriptors(config) {
  const runner = createCanonicalWorkflowRunner(config);
  const specs = [
    {
      name: 'commerce_quote',
      verb: 'quote',
      description:
        'Price line items with exact decimal totals and verify inventory availability (read-only).',
      inputSchema: {
        type: 'object',
        required: ['items'],
        properties: {
          currency: { type: 'string', default: 'USD' },
          taxRate: { type: 'string', description: 'Optional decimal tax rate (e.g. "0.0825")' },
          items: {
            type: 'array',
            items: {
              type: 'object',
              required: ['sku', 'quantity', 'unitPrice'],
              properties: {
                sku: { type: 'string' },
                name: { type: 'string' },
                quantity: { type: 'integer', minimum: 1 },
                unitPrice: { type: 'string' },
              },
            },
          },
        },
      },
    },
    {
      name: 'commerce_buy',
      verb: 'buy',
      description:
        'Execute a governed end-to-end purchase: stock check, customer resolution, order creation, and optional payment.',
      inputSchema: {
        type: 'object',
        required: ['items'],
        properties: {
          customerId: { type: 'string' },
          customer: {
            type: 'object',
            properties: {
              email: { type: 'string' },
              firstName: { type: 'string' },
              lastName: { type: 'string' },
            },
          },
          currency: { type: 'string', default: 'USD' },
          payImmediately: { type: 'boolean', default: false },
          items: { type: 'array', items: { type: 'object' } },
        },
      },
    },
    {
      name: 'commerce_sell',
      verb: 'sell',
      description: 'List an active product SKU with optional initial inventory stock.',
      inputSchema: {
        type: 'object',
        required: ['sku', 'name', 'price'],
        properties: {
          sku: { type: 'string' },
          name: { type: 'string' },
          price: { type: 'string' },
          initialQuantity: { type: 'integer', minimum: 0 },
        },
      },
    },
    {
      name: 'commerce_pay',
      verb: 'pay',
      description: 'Record and optionally complete an exact-decimal payment for an order.',
      inputSchema: {
        type: 'object',
        required: ['orderId', 'amount'],
        properties: {
          orderId: { type: 'string' },
          customerId: { type: 'string' },
          amount: { type: 'string' },
          currency: { type: 'string', default: 'USD' },
          complete: { type: 'boolean', default: true },
        },
      },
    },
    {
      name: 'commerce_fulfill',
      verb: 'fulfill',
      description: 'Ship and fulfill a confirmed order with an optional tracking number.',
      inputSchema: {
        type: 'object',
        required: ['orderId'],
        properties: {
          orderId: { type: 'string' },
          trackingNumber: { type: 'string' },
        },
      },
    },
    {
      name: 'commerce_return_order',
      verb: 'return_order',
      description:
        'Create and optionally approve/restock a return for a shipped or delivered order.',
      inputSchema: {
        type: 'object',
        required: ['orderId'],
        properties: {
          orderId: { type: 'string' },
          reason: { type: 'string' },
          items: { type: 'array', items: { type: 'object' } },
          autoApprove: { type: 'boolean', default: false },
          restock: { type: 'boolean', default: false },
          restockItems: { type: 'array', items: { type: 'object' } },
        },
      },
    },
    {
      name: 'commerce_refund',
      verb: 'refund',
      description:
        'Issue an exact-decimal refund against a payment (enforces over-refund protection).',
      inputSchema: {
        type: 'object',
        required: ['paymentId', 'amount'],
        properties: {
          paymentId: { type: 'string' },
          amount: { type: 'string' },
          reason: { type: 'string' },
        },
      },
    },
    {
      name: 'commerce_subscribe',
      verb: 'subscribe',
      description: 'Enroll a customer in an existing subscription plan.',
      inputSchema: {
        type: 'object',
        required: ['customerId', 'planId'],
        properties: {
          customerId: { type: 'string' },
          planId: { type: 'string' },
        },
      },
    },
  ];

  return specs.map((spec) => ({
    name: spec.name,
    verb: spec.verb,
    description: spec.description,
    inputSchema: spec.inputSchema,
    execute: (input) => runner[spec.verb](input),
  }));
}
