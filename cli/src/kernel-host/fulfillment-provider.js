// Provider-side operations. Use a separate account credential for each configured store.
import { EasyPostAdapter } from '../adapters/easypost.js';
import { StripeAdapter } from '../adapters/stripe/index.js';
import { hostEffectDigest } from '../kernel-host-digest.js';
import { decimal } from '../tools/providers/money.js';

function assert(condition, message) {
  if (!condition) throw new Error(message);
}
function id(value, prefix) {
  assert(
    typeof value === 'string' && value.startsWith(prefix) && /^[a-zA-Z0-9_]{1,200}$/.test(value),
    'Invalid provider object identifier',
  );
  return value;
}
function providerMatches(args, provider) {
  assert(args.providerId === undefined || args.providerId === provider, 'Provider mismatch');
}
function confirmed(reference, result) {
  return { confirmed: true, reference, result: { success: true, ...result } };
}

// Persist the authenticated provider event and its object state together. Webhook arguments
// are a delivery notification; the account-authenticated GET supplies the evidence.
function eventRecorder(db, provider, account, parse, retrieve) {
  const accountDigest = hostEffectDigest(account);
  db.exec(`CREATE TABLE IF NOT EXISTS kernel_fulfillment_provider_events(
    scope_digest TEXT NOT NULL,provider TEXT NOT NULL,event_id TEXT NOT NULL,event_type TEXT NOT NULL,
    object_id TEXT NOT NULL,object_digest TEXT NOT NULL,event_digest TEXT NOT NULL,result TEXT NOT NULL,
    PRIMARY KEY(scope_digest,provider,event_id))`);
  const save = db.prepare(
    'INSERT INTO kernel_fulfillment_provider_events VALUES(?,?,?,?,?,?,?,?) ON CONFLICT DO NOTHING',
  );
  const get = db.prepare(
    'SELECT event_type,object_digest,event_digest,result FROM kernel_fulfillment_provider_events WHERE scope_digest=? AND provider=? AND event_id=?',
  );
  return async ({ args, scope }) => {
    providerMatches(args, provider);
    const eventId = id(args.eventId, 'evt_');
    const scopeDigest = hostEffectDigest({ scope, accountDigest });
    const cached = get.get(scopeDigest, provider, eventId);
    function verify(record) {
      assert(record.event_type === args.eventType, 'Provider event type mismatch');
      if (args.payload !== undefined)
        assert(
          [record.event_digest, record.object_digest].includes(hostEffectDigest(args.payload)),
          'Provider event payload mismatch',
        );
      return confirmed(eventId, JSON.parse(record.result));
    }
    if (cached) return verify(cached);
    const event = await retrieve(eventId);
    assert(event.id === eventId, 'Provider event identity mismatch');
    const { type, object, objectId = object?.id } = parse(event);
    assert(typeof objectId === 'string' && objectId.length > 0, 'Missing provider object');
    const result = {
      success: true,
      provider,
      eventId,
      eventType: type,
      objectId,
      ...(typeof object.status === 'string' ? { status: object.status } : {}),
    };
    const record = {
      event_type: type,
      object_digest: hostEffectDigest(object),
      event_digest: hostEffectDigest(event),
      result: JSON.stringify(result),
    };
    verify(record);
    save.run(
      scopeDigest,
      provider,
      eventId,
      type,
      objectId,
      record.object_digest,
      record.event_digest,
      record.result,
    );
    const stored = get.get(scopeDigest, provider, eventId);
    assert(stored.object_digest === record.object_digest, 'Conflicting provider event');
    return verify(stored);
  };
}

export function stripeTaxHostOperations({
  db,
  apiKey,
  stripeAccountId,
  fetchImpl,
  liveMode = true,
}) {
  assert(typeof apiKey === 'string' && apiKey.length > 0, 'A Stripe Tax account key is required');
  const stripe = new StripeAdapter({ apiKey, stripeAccountId, fetchImpl });
  async function run({ args, commandId, idempotencyKey }, reverse) {
    providerMatches(args, 'stripe_tax');
    const reference = reverse ? commandId : (args.transactionReference ?? commandId);
    const options = { idempotencyKey };
    const transaction = reverse
      ? await stripe.reverseTaxTransaction(id(args.transactionId, 'tax_'), reference, options)
      : await stripe.createTaxTransaction(id(args.quoteId, 'taxcalc_'), reference, options);
    id(transaction.id, 'tax_');
    assert(
      transaction.livemode === liveMode &&
        transaction.object === 'tax.transaction' &&
        transaction.reference === reference &&
        transaction.type === (reverse ? 'reversal' : 'transaction'),
      'Unconfirmed Stripe Tax transaction',
    );
    if (reverse)
      assert(
        transaction.reversal?.original_transaction === args.transactionId,
        'Stripe reversed a different transaction',
      );
    return confirmed(transaction.id, {
      provider: 'stripe_tax',
      transaction: {
        id: transaction.id,
        reference,
        status: reverse ? 'voided' : 'committed',
        ...(reverse ? { originalTransactionId: args.transactionId } : { quoteId: args.quoteId }),
      },
    });
  }
  return {
    commit_tax_transaction: (ctx) => run(ctx, false),
    void_tax_transaction: (ctx) => run(ctx, true),
    ingest_tax_provider_webhook: eventRecorder(
      db,
      'stripe_tax',
      { apiKey, stripeAccountId: stripeAccountId ?? null, liveMode },
      (event) => {
        assert(
          event.object === 'event' &&
            event.livemode === liveMode &&
            (!event.account || event.account === stripeAccountId) &&
            event.type?.startsWith('tax.') &&
            event.data?.object?.object?.startsWith('tax.'),
          'Invalid Stripe Tax event',
        );
        const object = event.data.object;
        return {
          type: event.type,
          object,
          objectId: object.object === 'tax.settings' ? 'tax.settings' : object.id,
        };
      },
      (id) => stripe.retrieveProviderEvent(id),
    ),
  };
}

function address(input) {
  assert(
    input?.line1 && input.city && input.postalCode && input.country,
    'A postal address is required for a carrier quote',
  );
  return {
    name: input.name,
    street1: input.line1,
    street2: input.line2,
    city: input.city,
    state: input.state,
    zip: input.postalCode,
    country: input.country,
    phone: input.phone,
  };
}
function parcel(args) {
  let p;
  if (args.parcels?.length === 1 && !args.items) p = args.parcels[0];
  else if (
    !args.parcels &&
    args.items?.length &&
    args.items.every((i) => i.weightGrams > 0 && Number.isSafeInteger(i.quantity) && i.quantity > 0)
  ) {
    p = {
      weightGrams: args.items
        .reduce((total, i) => total.plus(decimal(i.weightGrams).times(i.quantity)), decimal('0'))
        .toString(),
    };
  } else throw new Error('A single physical parcel with known weight is required');
  const measurement = (n, divisor) => decimal(n).dividedBy(divisor).toFixed(4);
  assert(decimal(p.weightGrams).gt(0), 'Positive parcel weight is required');
  const result = { weight: measurement(p.weightGrams, '28.349523125') };
  for (const key of ['length', 'width', 'height'])
    if (p[key + 'Cm'] !== undefined) result[key] = measurement(p[key + 'Cm'], '2.54');
  return result;
}

export function easyPostHostOperations({ db, apiKey, fetchImpl, liveMode = true }) {
  const carrier = new EasyPostAdapter({ apiKey, fetchImpl });
  const mode = liveMode ? 'production' : 'test';
  async function create({ args, idempotencyKey }) {
    providerMatches(args, 'easypost');
    const currency = (args.currency ?? 'USD').toUpperCase();
    let rate;
    if (args.rateId) {
      assert(
        !args.originAddress && !args.destinationAddress && !args.parcels && !args.items,
        'A quoted rate already binds its addresses and parcel',
      );
      rate = await carrier.rate(id(args.rateId, 'rate_'));
      assert(rate.id === args.rateId, 'Mismatched quoted rate');
    } else {
      assert(
        typeof args.serviceCode === 'string' && args.serviceCode,
        'A carrier service or rate ID is required',
      );
      const shipment = await carrier.quote(
        {
          from_address: address(args.originAddress),
          to_address: address(args.destinationAddress),
          parcel: parcel(args),
          reference: args.shipmentId ?? args.orderId,
        },
        'quote-' + hostEffectDigest(idempotencyKey),
      );
      id(shipment.id, 'shp_');
      assert(shipment.mode === mode, 'Mismatched EasyPost mode');
      const matches = (shipment.rates ?? []).filter(
        (r) => r.service === args.serviceCode && r.currency === currency,
      );
      assert(matches.length === 1, 'The selected service requires an unambiguous carrier rate');
      rate = matches[0];
      assert(rate.shipment_id === shipment.id, 'Rate belongs to another shipment');
    }
    id(rate.id, 'rate_');
    id(rate.shipment_id, 'shp_');
    assert(
      rate.mode === mode &&
        currency === rate.currency &&
        (!args.serviceCode || rate.service === args.serviceCode),
      'Carrier quote mismatch',
    );
    assert(typeof rate.rate === 'string' && decimal(rate.rate).gte(0), 'Missing exact quote');
    const bought = await carrier.buy(rate.shipment_id, rate.id, idempotencyKey);
    assert(
      bought.id === rate.shipment_id &&
        bought.mode === mode &&
        bought.selected_rate?.id === rate.id &&
        bought.selected_rate?.currency === rate.currency &&
        typeof bought.selected_rate.rate === 'string' &&
        decimal(bought.selected_rate.rate).eq(rate.rate) &&
        bought.postage_label?.id &&
        bought.tracking_code,
      'Unconfirmed carrier purchase',
    );
    return confirmed(bought.id, {
      provider: 'easypost',
      label: {
        id: bought.id,
        rateId: rate.id,
        postageLabelId: bought.postage_label.id,
        trackingNumber: bought.tracking_code,
        amount: bought.selected_rate.rate,
        currency: rate.currency,
        status: 'purchased',
        ...(args.orderId ? { orderId: args.orderId } : {}),
        ...(args.shipmentId ? { shipmentId: args.shipmentId } : {}),
      },
    });
  }
  return {
    create_shipping_label: create,
    async void_shipping_label({ args, idempotencyKey }) {
      providerMatches(args, 'easypost');
      const labelId = id(args.labelId, 'shp_');
      const shipment = await carrier.shipment(labelId);
      assert(shipment.id === labelId && shipment.mode === mode, 'Mismatched carrier shipment');
      // A submitted refund can settle days later. A fresh command may confirm it
      // by authenticated readback without submitting another refund request.
      const refund =
        shipment.refund_status === null ? await carrier.refund(labelId, idempotencyKey) : shipment;
      assert(
        refund.id === labelId && refund.mode === mode && refund.refund_status === 'refunded',
        'Carrier refund needs reconciliation',
      );
      return confirmed(labelId, { provider: 'easypost', label: { id: labelId, status: 'voided' } });
    },
    ingest_shipping_provider_webhook: eventRecorder(
      db,
      'easypost',
      { apiKey, liveMode },
      (event) => {
        assert(
          event.object === 'Event' &&
            event.mode === mode &&
            /^(?:tracker|refund|shipment)\./.test(event.description),
          'Invalid carrier event',
        );
        return { type: event.description, object: event.result };
      },
      (eventId) => carrier.event(eventId),
    ),
  };
}
