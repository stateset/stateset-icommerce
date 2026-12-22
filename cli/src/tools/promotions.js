/**
 * Promotions & Discounts Tools Module
 */

import { z } from 'zod';
import { nonnegativeDecimalString } from '../utils/decimal-schema.js';

function exactDiscountInputs(input) {
  const result = { ...input };
  for (const key of ['percentageOff', 'fixedAmountOff', 'maxDiscountAmount']) {
    if (typeof input[key] === 'string') {
      delete result[key];
      result[key + 'Exact'] = input[key];
    }
  }
  return result;
}

/**
 * Normalise an optional ISO-8601 date/datetime to the RFC 3339 string the
 * binding parses. Absent stays `undefined` (the binding's `Option<String>`
 * refuses `null`); an unparseable value throws a validation error.
 * @param {string | undefined} value
 * @param {string} field
 * @returns {string | undefined}
 */
function toRfc3339(value, field) {
  if (value === undefined || value === null || value === '') return undefined;
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) {
    throw new Error(`${field} must be an ISO 8601 date or datetime, got "${value}"`);
  }
  return date.toISOString();
}

/**
 * Drop undefined/null keys so absent optionals reach the binding as absent.
 * @template {Record<string, unknown>} T
 * @param {T} input
 * @returns {T}
 */
function omitAbsent(input) {
  return /** @type {T} */ (
    Object.fromEntries(
      Object.entries(input).filter(([, value]) => value !== undefined && value !== null),
    )
  );
}

/**
 * A code passed to an ID lookup produces a validation error in the native
 * binding before the code fallback runs. That is an expected lookup path, so
 * keep it quiet while retaining diagnostics for unexpected failures.
 * @param {unknown} error
 * @returns {boolean}
 */
function isExpectedIdentifierValidation(error) {
  const message = error instanceof Error ? error.message : String(error ?? '');
  return error?.code === 'VALIDATION' || /invalid\s+uuid/i.test(message);
}

const CONDITION_TYPES = [
  'minimum_subtotal',
  'minimum_quantity',
  'product_in_cart',
  'category_in_cart',
  'sku_in_cart',
  'customer_group',
  'first_order',
  'customer_email_domain',
  'shipping_country',
  'shipping_state',
  'payment_method',
  'cart_item_count',
  'customer_id',
];

const CONDITION_OPERATORS = [
  'equals',
  'not_equals',
  'greater_than',
  'greater_than_or_equal',
  'less_than',
  'less_than_or_equal',
  'contains',
  'not_contains',
  'in',
  'not_in',
];

const conditionSchema = z.object({
  conditionType: z.enum(CONDITION_TYPES).describe('What the condition tests'),
  operator: z.enum(CONDITION_OPERATORS).describe('How the value is compared'),
  value: z
    .string()
    .describe(
      'Value compared against: a decimal (minimum_subtotal), an integer (minimum_quantity, cart_item_count), true/false (first_order), or a comma-separated list (SKUs, UUIDs, countries)',
    ),
  isRequired: z
    .boolean()
    .optional()
    .describe(
      'Required conditions must all hold; otherwise at least one optional one must (default true)',
    ),
});

/** The parts of a promotion evaluation an agent acts on, money as exact strings. */
function summarizeEvaluation(result) {
  return {
    originalSubtotal: result.originalSubtotalExact,
    totalDiscount: result.totalDiscountExact,
    discountedSubtotal: result.discountedSubtotalExact,
    shippingDiscount: result.shippingDiscountExact,
    grandTotal: result.grandTotalExact,
    appliedPromotions: result.appliedPromotions.map((p) => ({
      promotionId: p.promotionId,
      name: p.promotionName,
      type: p.discountType,
      discountAmount: p.discountAmountExact,
      couponCode: p.couponCode,
    })),
    rejectedPromotions: (result.rejectedPromotions || []).map((p) => ({
      promotionId: p.promotionId,
      couponCode: p.couponCode,
      reason: p.reason,
      reasonCode: p.reasonCode,
    })),
  };
}

export const promotionTools = [
  {
    name: 'list_promotions',
    description:
      'List all promotions. Shows active, paused, and scheduled promotions with their discount details.',
    inputSchema: {
      status: z
        .enum(['active', 'paused', 'draft', 'expired', 'scheduled'])
        .optional()
        .describe('Filter by promotion status'),
      type: z
        .enum([
          'percentage_off',
          'fixed_amount_off',
          'buy_x_get_y',
          'free_shipping',
          'tiered_discount',
        ])
        .optional()
        .describe('Filter by promotion type'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const filter = {};
      if (params.status) filter.status = params.status;
      if (params.type) filter.promotionType = params.type;
      const promotions = await commerce.promotions().list(filter);
      return {
        success: true,
        count: promotions.length,
        promotions: promotions.map((p) => ({
          id: p.id,
          code: p.code,
          name: p.name,
          type: p.promotionType,
          status: p.status,
          trigger: p.trigger,
          percentageOff: p.percentageOff,
          fixedAmountOff: p.fixedAmountOff,
          fixedAmountOffExact: p.fixedAmountOffExact,
          startsAt: p.startsAt,
          endsAt: p.endsAt,
          usageCount: p.usageCount,
        })),
      };
    },
  },
  {
    name: 'get_promotion',
    description: 'Get a promotion by ID or internal code.',
    inputSchema: { identifier: z.string().min(1).describe('Promotion ID (UUID) or internal code') },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const { identifier } = params;
      let promotion;
      try {
        promotion = await commerce.promotions().get(identifier);
      } catch (err) {
        if (!isExpectedIdentifierValidation(err)) {
          console.debug(
            '[promotions] Promotion get by ID failed, trying code lookup:',
            err.message || err,
          );
        }
        promotion = await commerce.promotions().getByCode(identifier);
      }
      if (!promotion) return { success: false, error: 'Promotion not found' };
      return {
        success: true,
        promotion: {
          id: promotion.id,
          code: promotion.code,
          name: promotion.name,
          description: promotion.description,
          type: promotion.promotionType,
          status: promotion.status,
          trigger: promotion.trigger,
          target: promotion.target,
          percentageOff: promotion.percentageOff,
          fixedAmountOff: promotion.fixedAmountOff,
          fixedAmountOffExact: promotion.fixedAmountOffExact,
          maxDiscount: promotion.maxDiscountAmount,
          maxDiscountExact: promotion.maxDiscountAmountExact,
          startsAt: promotion.startsAt,
          endsAt: promotion.endsAt,
          usageCount: promotion.usageCount,
          usageLimit: promotion.totalUsageLimit,
          conditions: promotion.conditions,
        },
      };
    },
  },
  {
    name: 'update_promotion',
    description: 'Update an existing promotion. Requires --apply flag.',
    inputSchema: {
      promotionId: z.string().min(1).describe('Promotion ID'),
      updates: z
        .object({
          name: z.string().min(1).optional(),
          description: z.string().optional(),
          status: z.enum(['draft', 'active', 'paused', 'expired', 'archived']).optional(),
          trigger: z.enum(['automatic', 'coupon_code', 'both']).optional(),
          stacking: z.enum(['stackable', 'exclusive', 'stack_with_shipping']).optional(),
          percentageOff: z
            .union([
              nonnegativeDecimalString.refine((s) => /^(?:0+(?:\.\d+)?|0*1(?:\.0+)?)$/.test(s)),
              z.number().min(0).max(1),
            ])
            .optional(),
          fixedAmountOff: z.union([nonnegativeDecimalString, z.number().nonnegative()]).optional(),
          maxDiscountAmount: z
            .union([nonnegativeDecimalString, z.number().nonnegative()])
            .optional(),
          startsAt: z.string().optional(),
          endsAt: z.string().optional(),
          totalUsageLimit: z.number().int().positive().optional(),
          perCustomerLimit: z.number().int().positive().optional(),
          priority: z.number().int().optional(),
          applicableSkus: z.array(z.string().min(1)).optional(),
          conditions: z.array(conditionSchema).optional(),
        })
        .strict()
        .describe('Partial promotion fields to update'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply)
        return {
          success: false,
          error: 'Update operation not allowed. The --apply flag must be set.',
          hint: 'Run with --apply to enable write operations.',
          wouldUpdate: { promotionId: params.promotionId, updates: params.updates },
        };
      const promotion = await commerce
        .promotions()
        .update(params.promotionId, exactDiscountInputs(params.updates));
      return {
        success: true,
        message: 'Promotion updated',
        promotion: {
          id: promotion.id,
          name: promotion.name,
          status: promotion.status,
        },
      };
    },
  },
  {
    name: 'create_promotion',
    description:
      'Create a new promotion. Supports percentage off, fixed amount off, BOGO, free shipping, tiered, and first-order discounts, optionally scoped to SKUs and gated by conditions.',
    inputSchema: {
      name: z.string().min(1).describe('Promotion name (e.g., "Summer Sale")'),
      type: z
        .enum([
          'percentage_off',
          'fixed_amount_off',
          'buy_x_get_y',
          'free_shipping',
          'tiered_discount',
          'first_order_discount',
        ])
        .describe(
          'Type of discount (first_order_discount applies only to a customer with no prior orders)',
        ),
      trigger: z
        .enum(['automatic', 'coupon_code', 'both'])
        .default('automatic')
        .describe('How the promotion is triggered'),
      percentageOff: z
        .union([
          nonnegativeDecimalString.refine((s) => /^(?:0+(?:\.\d+)?|0*1(?:\.0+)?)$/.test(s)),
          z.number().min(0).max(1),
        ])
        .optional()
        .describe('Percentage discount (0.20 = 20% off)'),
      fixedAmountOff: z
        .union([nonnegativeDecimalString, z.number().nonnegative()])
        .optional()
        .describe('Fixed amount discount in dollars'),
      maxDiscountAmount: z
        .union([nonnegativeDecimalString, z.number().nonnegative()])
        .optional()
        .describe('Maximum discount cap'),
      description: z.string().optional().describe('Public description'),
      startsAt: z.string().optional().describe('Start date (ISO 8601)'),
      endsAt: z.string().optional().describe('End date (ISO 8601)'),
      applicableSkus: z
        .array(z.string().min(1))
        .optional()
        .describe('Only these SKUs are discounted (default: the whole order)'),
      conditions: z
        .array(conditionSchema)
        .optional()
        .describe('Conditions the cart must meet, validated before anything is stored'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply)
        return {
          success: false,
          error: 'Create operation not allowed. The --apply flag must be set to create promotions.',
          hint: 'Run with --apply to enable write operations.',
          wouldCreate: params,
        };
      // The tool's snake_case enums are the binding's PromotionTypeInput /
      // PromotionTriggerInput literals verbatim.
      const promotion = await commerce.promotions().create(
        omitAbsent({
          name: params.name,
          description: params.description,
          promotionType: params.type,
          trigger: params.trigger ?? 'automatic',
          target: 'order',
          stacking: 'stackable',
          ...exactDiscountInputs({
            percentageOff: params.percentageOff,
            fixedAmountOff: params.fixedAmountOff,
            maxDiscountAmount: params.maxDiscountAmount,
          }),
          startsAt: toRfc3339(params.startsAt, 'startsAt'),
          endsAt: toRfc3339(params.endsAt, 'endsAt'),
          applicableSkus: params.applicableSkus,
          conditions: params.conditions,
          priority: 1,
        }),
      );
      return {
        success: true,
        message: 'Promotion created successfully (status: draft)',
        hint: 'Use activate_promotion to make it live',
        promotion: {
          id: promotion.id,
          code: promotion.code,
          name: promotion.name,
          type: promotion.promotionType,
          status: promotion.status,
          conditions: promotion.conditions,
        },
      };
    },
  },
  {
    name: 'add_promotion_condition',
    description:
      'Add a condition to an existing promotion (minimum subtotal, first order, shipping country, SKU in cart, ...). The condition is validated before it is stored. Requires --apply.',
    inputSchema: {
      promotionId: z.string().min(1).describe('Promotion ID (UUID)'),
      condition: conditionSchema,
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply)
        return {
          success: false,
          error: 'Add condition operation not allowed. The --apply flag must be set.',
          hint: 'Run with --apply to enable write operations.',
          wouldAdd: params,
        };
      const promotion = await commerce
        .promotions()
        .addCondition(params.promotionId, params.condition);
      return {
        success: true,
        message: 'Condition added',
        promotion: {
          id: promotion.id,
          name: promotion.name,
          status: promotion.status,
          conditions: promotion.conditions,
        },
      };
    },
  },
  {
    name: 'delete_promotion',
    description: 'Delete a promotion. Requires --apply flag.',
    inputSchema: { promotionId: z.string().min(1).describe('Promotion ID to delete') },
    permission: 'delete',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply)
        return {
          success: false,
          error: 'Delete operation not allowed. The --apply flag must be set.',
          hint: 'Run with --apply to enable write operations.',
          wouldDelete: params.promotionId,
        };
      await commerce.promotions().delete(params.promotionId);
      return { success: true, message: 'Promotion deleted', promotionId: params.promotionId };
    },
  },
  {
    name: 'activate_promotion',
    description: 'Activate a promotion to make it available for use.',
    inputSchema: { promotionId: z.string().min(1).describe('Promotion ID to activate') },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      const { promotionId } = params;
      if (!allowApply)
        return {
          success: false,
          error: 'Activate operation not allowed. The --apply flag must be set.',
          hint: 'Run with --apply to enable write operations.',
          wouldActivate: promotionId,
        };
      const promotion = await commerce.promotions().activate(promotionId);
      return {
        success: true,
        message: 'Promotion activated',
        promotion: { id: promotion.id, name: promotion.name, status: promotion.status },
      };
    },
  },
  {
    name: 'deactivate_promotion',
    description: 'Pause/deactivate a promotion.',
    inputSchema: { promotionId: z.string().min(1).describe('Promotion ID to deactivate') },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      const { promotionId } = params;
      if (!allowApply)
        return {
          success: false,
          error: 'Deactivate operation not allowed. The --apply flag must be set.',
          hint: 'Run with --apply to enable write operations.',
          wouldDeactivate: promotionId,
        };
      const promotion = await commerce.promotions().deactivate(promotionId);
      return {
        success: true,
        message: 'Promotion deactivated',
        promotion: { id: promotion.id, name: promotion.name, status: promotion.status },
      };
    },
  },
  {
    name: 'create_coupon',
    description: 'Create a coupon code for a promotion.',
    inputSchema: {
      promotionId: z.string().min(1).describe('Promotion ID to create coupon for'),
      code: z.string().min(1).describe('Coupon code (e.g., "SUMMER25")'),
      usageLimit: z
        .number()
        .int()
        .positive()
        .optional()
        .describe('Maximum number of times this coupon can be used'),
      perCustomerLimit: z.number().int().positive().optional().describe('Max uses per customer'),
      startsAt: z.string().optional().describe('Coupon valid from (ISO 8601)'),
      endsAt: z.string().optional().describe('Coupon valid until (ISO 8601)'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply)
        return {
          success: false,
          error: 'Create operation not allowed. The --apply flag must be set to create coupons.',
          hint: 'Run with --apply to enable write operations.',
          wouldCreate: params,
        };
      const coupon = await commerce.promotions().createCoupon(
        omitAbsent({
          promotionId: params.promotionId,
          code: params.code.toUpperCase(),
          usageLimit: params.usageLimit,
          perCustomerLimit: params.perCustomerLimit,
          startsAt: toRfc3339(params.startsAt, 'startsAt'),
          endsAt: toRfc3339(params.endsAt, 'endsAt'),
        }),
      );
      return {
        success: true,
        message: 'Coupon code created',
        coupon: {
          id: coupon.id,
          code: coupon.code,
          promotionId: coupon.promotionId,
          usageLimit: coupon.usageLimit,
          usageCount: coupon.usageCount,
          status: coupon.status,
        },
      };
    },
  },
  {
    name: 'get_coupon',
    description: 'Get a coupon by ID or code.',
    inputSchema: {
      identifier: z.string().min(1).describe('Coupon ID or coupon code'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      let coupon;
      try {
        coupon = await commerce.promotions().getCoupon(params.identifier);
      } catch (err) {
        if (!isExpectedIdentifierValidation(err)) {
          console.debug(
            '[promotions] Coupon get by ID failed, trying code lookup:',
            err.message || err,
          );
        }
        coupon = await commerce.promotions().getCouponByCode(params.identifier);
      }
      if (!coupon) {
        return { success: false, error: 'Coupon not found' };
      }
      return { success: true, coupon };
    },
  },
  {
    name: 'validate_coupon',
    description: 'Check if a coupon code is valid and can be used.',
    inputSchema: { code: z.string().min(1).describe('Coupon code to validate') },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const { code } = params;
      const coupon = await commerce.promotions().validateCoupon(code.toUpperCase());
      if (!coupon)
        return { success: true, valid: false, message: 'Invalid or expired coupon code' };
      const promotion = await commerce.promotions().get(coupon.promotionId);
      return {
        success: true,
        valid: true,
        coupon: {
          code: coupon.code,
          promotionName: promotion?.name,
          discountType: promotion?.promotionType,
          percentageOff: promotion?.percentageOff,
          fixedAmountOff: promotion?.fixedAmountOff,
          fixedAmountOffExact: promotion?.fixedAmountOffExact,
          usageRemaining: coupon.usageLimit ? coupon.usageLimit - coupon.usageCount : 'unlimited',
        },
      };
    },
  },
  {
    name: 'list_coupons',
    description: 'List coupon codes with optional filters.',
    inputSchema: {
      promotionId: z.string().optional().describe('Filter by promotion ID'),
      status: z
        .enum(['active', 'expired', 'depleted', 'disabled'])
        .optional()
        .describe('Filter by status'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const filter = {};
      if (params.promotionId) filter.promotionId = params.promotionId;
      if (params.status) filter.status = params.status;
      const coupons = await commerce.promotions().listCoupons(filter);
      return {
        success: true,
        count: coupons.length,
        coupons: coupons.map((c) => ({
          id: c.id,
          code: c.code,
          promotionId: c.promotionId,
          status: c.status,
          usageCount: c.usageCount,
          usageLimit: c.usageLimit,
          startsAt: c.startsAt,
          endsAt: c.endsAt,
        })),
      };
    },
  },
  {
    name: 'get_active_promotions',
    description: 'Get all currently active promotions.',
    inputSchema: {},
    permission: 'read',
    handler: async ({ commerce }) => {
      const promotions = await commerce.promotions().getActive();
      return {
        success: true,
        count: promotions.length,
        promotions: promotions.map((p) => ({
          id: p.id,
          name: p.name,
          code: p.code,
          type: p.promotionType,
          trigger: p.trigger,
          percentageOff: p.percentageOff,
          fixedAmountOff: p.fixedAmountOff,
          fixedAmountOffExact: p.fixedAmountOffExact,
          endsAt: p.endsAt,
        })),
      };
    },
  },
  {
    name: 'check_promotion_validity',
    description: 'Check whether a promotion is currently valid and eligible to apply.',
    inputSchema: {
      promotionId: z.string().min(1).describe('Promotion ID'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const valid = await commerce.promotions().isValid(params.promotionId);
      return { success: true, promotionId: params.promotionId, valid };
    },
  },
  {
    name: 'apply_cart_promotions',
    description:
      'Calculate and apply all applicable promotions to a cart. Uses coupon codes on the cart and automatic promotions.',
    inputSchema: { cartId: z.string().min(1).describe('Cart ID to apply promotions to') },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      const { cartId } = params;
      if (!allowApply)
        return {
          success: false,
          error: 'Apply operation not allowed. The --apply flag must be set.',
          hint: 'Run with --apply to enable write operations.',
          wouldApplyTo: cartId,
        };
      const result = await commerce.promotions().applyToCart(cartId);
      return { success: true, cartId, ...summarizeEvaluation(result) };
    },
  },
  {
    name: 'quote_promotions',
    description:
      'Price a basket against every active promotion and the given coupon codes WITHOUT writing anything: returns the discount, what applied, and what was refused and why. Use it before a cart exists, or to explain why a coupon does not apply.',
    inputSchema: {
      lineItems: z
        .array(
          z.object({
            id: z.string().min(1).describe('Line identifier'),
            sku: z.string().optional(),
            productId: z.string().optional().describe('Product UUID'),
            variantId: z.string().optional().describe('Variant UUID'),
            categoryIds: z.array(z.string()).optional().describe('Category UUIDs'),
            quantity: z.number().int().positive(),
            unitPrice: z.number().nonnegative(),
            lineTotal: z.number().nonnegative(),
          }),
        )
        .describe('Basket lines'),
      subtotal: z.number().nonnegative().describe('Basket subtotal'),
      couponCodes: z.array(z.string().min(1)).optional(),
      shippingAmount: z.number().nonnegative().optional(),
      customerId: z
        .string()
        .optional()
        .describe('Customer UUID; enables customer-targeted and first-order promotions'),
      shippingCountry: z.string().optional(),
      shippingState: z.string().optional(),
      currency: z.string().optional().describe('ISO 4217 code (default: the store base currency)'),
    },
    permission: 'read',
    handler: async ({ commerce, params }) => {
      const result = await commerce.promotions().apply(params);
      return { success: true, ...summarizeEvaluation(result) };
    },
  },
  {
    name: 'record_promotion_usage',
    description: 'Record promotion usage after checkout completion. Requires --apply flag.',
    inputSchema: {
      promotionId: z.string().min(1).describe('Promotion ID'),
      discountAmount: z
        .union([nonnegativeDecimalString, z.number().min(0)])
        .describe('Discount amount applied'),
      currency: z.string().min(1).describe('Currency code'),
      couponId: z.string().optional().describe('Optional coupon ID'),
      customerId: z.string().optional().describe('Optional customer ID'),
      orderId: z.string().optional().describe('Optional order ID'),
      cartId: z.string().optional().describe('Optional cart ID'),
    },
    permission: 'write',
    handler: async ({ commerce, params, allowApply }) => {
      if (!allowApply)
        return {
          success: false,
          error: 'Record operation not allowed. The --apply flag must be set.',
          hint: 'Run with --apply to enable write operations.',
          wouldRecord: params,
        };
      const usage = await commerce
        .promotions()
        .recordUsage(
          params.promotionId,
          params.couponId,
          params.customerId,
          params.orderId,
          params.cartId,
          params.discountAmount,
          params.currency,
        );
      return { success: true, message: 'Promotion usage recorded', usage };
    },
  },
];

export default promotionTools;
