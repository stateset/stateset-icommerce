/**
 * Turnkey production host-effect adapters for Shippo (carrier), Avalara AvaTax,
 * and TaxJar, plus unified operator factory and uncertain-outcome reconciler.
 *
 * Every adapter enforces HTTPS-only endpoints, `redirect: 'error'`, strict
 * timeouts, exact decimal money/weight math, deterministic idempotency keys,
 * and operator-owned credentials (never read from model arguments).
 */
import { createPrivateKey, sign } from 'node:crypto';
import { hostEffectDigest } from '../kernel-host-digest.js';
import { decimal } from '../tools/providers/money.js';
import { easyPostHostOperations, stripeTaxHostOperations } from './fulfillment-provider.js';

const PROTOCOL = 'stateset.host-effect.v1';
const SAFE_ID_RE = /^[A-Za-z0-9_@.+:/=-]{1,200}$/;
const DEFAULT_TIMEOUT_MS = 15_000;

function assert(condition, message) {
  if (!condition) throw new Error(message);
}

function assertSafeId(value, label = 'provider identifier') {
  assert(
    typeof value === 'string' && SAFE_ID_RE.test(value) && !value.includes('..'),
    `Invalid ${label}`,
  );
  return value;
}

function assertHttpsBaseUrl(rawUrl, label) {
  let parsed;
  try {
    parsed = new URL(rawUrl);
  } catch {
    throw new Error(`Invalid ${label} URL`);
  }
  assert(
    parsed.protocol === 'https:' &&
      !parsed.username &&
      !parsed.password &&
      !parsed.search &&
      !parsed.hash,
    `${label} must be a clean HTTPS base URL`,
  );
  return parsed.origin + parsed.pathname.replace(/\/$/, '');
}

function providerMatches(args, expected) {
  assert(args?.providerId === undefined || args.providerId === expected, 'Provider mismatch');
}

function confirmed(reference, result) {
  return { confirmed: true, reference, result: { success: true, ...result } };
}

async function providerJsonRequest({
  fetchImpl = globalThis.fetch,
  url,
  method = 'GET',
  headers = {},
  body = undefined,
  timeoutMs = DEFAULT_TIMEOUT_MS,
}) {
  assert(typeof fetchImpl === 'function', 'A fetch implementation is required');
  const res = await fetchImpl(url, {
    method,
    headers: {
      accept: 'application/json',
      ...(body !== undefined ? { 'content-type': 'application/json' } : {}),
      ...headers,
    },
    ...(body !== undefined ? { body: JSON.stringify(body) } : {}),
    redirect: 'error',
    signal: AbortSignal.timeout(timeoutMs),
  });
  const text = await res.text();
  let data = null;
  if (text) {
    try {
      data = JSON.parse(text);
    } catch {
      data = { raw: text.slice(0, 512) };
    }
  }
  if (!res.ok) {
    const detail = data?.detail || data?.error?.message || data?.message || `HTTP ${res.status}`;
    throw new Error(`Provider request failed (${res.status}): ${detail}`);
  }
  return data;
}

function ensureEventsTable(db) {
  db.exec(`CREATE TABLE IF NOT EXISTS kernel_fulfillment_provider_events(
    scope_digest TEXT NOT NULL,provider TEXT NOT NULL,event_id TEXT NOT NULL,event_type TEXT NOT NULL,
    object_id TEXT NOT NULL,object_digest TEXT NOT NULL,event_digest TEXT NOT NULL,result TEXT NOT NULL,
    PRIMARY KEY(scope_digest,provider,event_id))`);
}

function createAuthenticatedEventRecorder(db, provider, account, parse, retrieve) {
  const accountDigest = hostEffectDigest(account);
  ensureEventsTable(db);
  const save = db.prepare(
    'INSERT INTO kernel_fulfillment_provider_events VALUES(?,?,?,?,?,?,?,?) ON CONFLICT DO NOTHING',
  );
  const get = db.prepare(
    'SELECT event_type,object_digest,event_digest,result FROM kernel_fulfillment_provider_events WHERE scope_digest=? AND provider=? AND event_id=?',
  );
  return async ({ args, scope }) => {
    providerMatches(args, provider);
    const eventId = assertSafeId(args.eventId, 'provider event ID');
    const scopeDigest = hostEffectDigest({ scope, accountDigest });
    const cached = get.get(scopeDigest, provider, eventId);
    const verify = (record) => {
      assert(record.event_type === args.eventType, 'Provider event type mismatch');
      if (args.payload !== undefined) {
        assert(
          [record.event_digest, record.object_digest].includes(hostEffectDigest(args.payload)),
          'Provider event payload mismatch',
        );
      }
      return confirmed(eventId, JSON.parse(record.result));
    };
    if (cached) return verify(cached);
    const event = await retrieve(eventId, args);
    const {
      type,
      object,
      objectId = object?.id || object?.object_id || object?.code,
    } = parse(event, args);
    assert(typeof objectId === 'string' && objectId.length > 0, 'Missing provider object identity');
    const result = {
      success: true,
      provider,
      eventId,
      eventType: type,
      objectId: String(objectId),
      ...(typeof object?.status === 'string' ? { status: object.status } : {}),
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
      String(objectId),
      record.object_digest,
      record.event_digest,
      record.result,
    );
    const stored = get.get(scopeDigest, provider, eventId);
    assert(stored.object_digest === record.object_digest, 'Conflicting provider event');
    return verify(stored);
  };
}

function normalizeShippoAddress(input) {
  assert(
    input?.line1 && input.city && input.postalCode && input.country,
    'A postal address is required for Shippo shipping',
  );
  return {
    name: input.name || 'Recipient',
    street1: input.line1,
    street2: input.line2 || '',
    city: input.city,
    state: input.state || '',
    zip: input.postalCode,
    country: input.country,
    phone: input.phone || '',
  };
}

function normalizeShippoParcel(args) {
  let p;
  if (args.parcels?.length === 1 && !args.items) {
    p = args.parcels[0];
  } else if (
    !args.parcels &&
    args.items?.length &&
    args.items.every((i) => i.weightGrams > 0 && Number.isSafeInteger(i.quantity) && i.quantity > 0)
  ) {
    p = {
      weightGrams: args.items
        .reduce((acc, i) => acc.plus(decimal(i.weightGrams).times(i.quantity)), decimal('0'))
        .toString(),
    };
  } else {
    throw new Error('A single parcel or weighted line items are required');
  }
  assert(decimal(p.weightGrams).gt(0), 'Positive parcel weight is required');
  return {
    weight: decimal(p.weightGrams).toFixed(4),
    mass_unit: 'g',
    distance_unit: 'cm',
    length: p.lengthCm !== undefined ? decimal(p.lengthCm).toFixed(2) : '10.00',
    width: p.widthCm !== undefined ? decimal(p.widthCm).toFixed(2) : '10.00',
    height: p.heightCm !== undefined ? decimal(p.heightCm).toFixed(2) : '5.00',
  };
}

/**
 * Shippo live carrier host-effect operations (`create_shipping_label`,
 * `void_shipping_label`, `ingest_shipping_provider_webhook`).
 */
export function shippoHostOperations({
  db,
  apiToken,
  apiBaseUrl = 'https://api.goshippo.com',
  fetchImpl,
  liveMode = true,
}) {
  assert(
    typeof apiToken === 'string' && apiToken.trim().length > 0,
    'A Shippo API token is required',
  );
  const base = assertHttpsBaseUrl(apiBaseUrl, 'Shippo API');
  const authHeaders = { authorization: `ShippoToken ${apiToken.trim()}` };
  const isTestExpected = !liveMode;

  const req = (method, endpoint, body) =>
    providerJsonRequest({
      fetchImpl,
      url: `${base}${endpoint}`,
      method,
      headers: authHeaders,
      body,
    });

  return {
    async create_shipping_label({ args, idempotencyKey }) {
      providerMatches(args, 'shippo');
      const currency = String(args.currency ?? 'USD').toUpperCase();
      let rate;
      if (args.rateId) {
        const rateId = assertSafeId(args.rateId, 'Shippo rate ID');
        rate = await req('GET', `/rates/${encodeURIComponent(rateId)}`);
        assert(rate?.object_id === rateId, 'Mismatched Shippo rate');
      } else {
        assert(
          typeof args.serviceCode === 'string' && args.serviceCode.length > 0,
          'A Shippo serviceCode or rateId is required',
        );
        const shipment = await req('POST', '/shipments/', {
          address_from: normalizeShippoAddress(args.originAddress),
          address_to: normalizeShippoAddress(args.destinationAddress),
          parcels: [normalizeShippoParcel(args)],
          async: false,
          metadata: `idem:${hostEffectDigest(idempotencyKey).slice(0, 32)}`,
        });
        assert(Boolean(shipment?.test) === isTestExpected, 'Mismatched Shippo environment mode');
        const matches = (shipment.rates ?? []).filter(
          (r) =>
            (r.servicelevel?.token === args.serviceCode ||
              r.servicelevel?.name === args.serviceCode) &&
            String(r.currency || '').toUpperCase() === currency,
        );
        assert(matches.length === 1, 'Selected Shippo service requires an unambiguous rate');
        rate = matches[0];
      }

      assert(Boolean(rate?.test) === isTestExpected, 'Mismatched Shippo rate mode');
      assert(
        typeof rate.amount === 'string' && decimal(rate.amount).gte(0),
        'Missing exact Shippo quote amount',
      );
      const tx = await req('POST', '/transactions/', {
        rate: rate.object_id,
        label_file_type: 'PDF',
        async: false,
        metadata: `idem:${hostEffectDigest(idempotencyKey).slice(0, 32)}`,
      });
      assert(
        tx?.status === 'SUCCESS' &&
          Boolean(tx?.test) === isTestExpected &&
          typeof tx.object_id === 'string' &&
          tx.tracking_number &&
          tx.label_url,
        'Unconfirmed Shippo label purchase',
      );
      return confirmed(tx.object_id, {
        provider: 'shippo',
        label: {
          id: tx.object_id,
          rateId: rate.object_id,
          trackingNumber: tx.tracking_number,
          labelUrl: tx.label_url,
          amount: decimal(rate.amount).toString(),
          currency,
          status: 'purchased',
          ...(args.orderId ? { orderId: args.orderId } : {}),
          ...(args.shipmentId ? { shipmentId: args.shipmentId } : {}),
        },
      });
    },

    async void_shipping_label({ args }) {
      providerMatches(args, 'shippo');
      const labelId = assertSafeId(args.labelId, 'Shippo transaction ID');
      const existing = await req('GET', `/transactions/${encodeURIComponent(labelId)}`);
      assert(
        existing?.object_id === labelId && Boolean(existing?.test) === isTestExpected,
        'Mismatched Shippo transaction',
      );
      if (existing.status !== 'REFUNDED') {
        const refund = await req('POST', '/refunds/', { transaction: labelId, async: false });
        assert(
          refund?.transaction === labelId &&
            ['SUCCESS', 'QUEUED', 'PENDING'].includes(refund?.status),
          'Shippo refund was not accepted',
        );
      }
      return confirmed(labelId, { provider: 'shippo', label: { id: labelId, status: 'voided' } });
    },

    ingest_shipping_provider_webhook: createAuthenticatedEventRecorder(
      db,
      'shippo',
      { apiTokenHash: hostEffectDigest(apiToken), liveMode },
      (event, args) => {
        assert(Boolean(event?.test) === isTestExpected, 'Mismatched Shippo webhook mode');
        return {
          type: args.eventType,
          object: event,
          objectId: event.object_id || event.tracking_number,
        };
      },
      (eventId, args) => {
        const txId = assertSafeId(args.objectId || eventId, 'Shippo transaction ID');
        return req('GET', `/transactions/${encodeURIComponent(txId)}`);
      },
    ),
  };
}

/**
 * Avalara AvaTax live host-effect operations (`commit_tax_transaction`,
 * `void_tax_transaction`, `ingest_tax_provider_webhook`).
 */
export function avalaraTaxHostOperations({
  db,
  accountId,
  licenseKey,
  companyCode,
  environment = 'production',
  apiBaseUrl,
  fetchImpl,
}) {
  assert(
    accountId && licenseKey && companyCode,
    'Avalara accountId, licenseKey, and companyCode are required',
  );
  assert(
    ['production', 'sandbox'].includes(environment),
    'Avalara environment must be production or sandbox',
  );
  const defaultBase =
    environment === 'sandbox' ? 'https://sandbox-rest.avatax.com' : 'https://rest.avatax.com';
  const base = assertHttpsBaseUrl(apiBaseUrl || defaultBase, 'Avalara AvaTax API');
  const basic = Buffer.from(`${accountId}:${licenseKey}`, 'utf8').toString('base64');
  const authHeaders = { authorization: `Basic ${basic}` };
  const safeCompany = assertSafeId(companyCode, 'Avalara companyCode');

  const req = (method, endpoint, body) =>
    providerJsonRequest({
      fetchImpl,
      url: `${base}${endpoint}`,
      method,
      headers: authHeaders,
      body,
    });

  return {
    async commit_tax_transaction({ args, commandId }) {
      providerMatches(args, 'avalara');
      const docCode = assertSafeId(args.transactionReference ?? commandId, 'Avalara document code');
      const lines = (args.lines ?? []).map((line, idx) => ({
        number: String(line.number ?? idx + 1),
        quantity: Number(decimal(line.quantity ?? '1').toString()),
        amount: Number(decimal(line.amount ?? '0').toString()),
        taxCode: line.taxCode,
        itemCode: line.sku || line.itemCode,
        description: line.description,
      }));
      assert(lines.length > 0, 'Avalara commit_tax_transaction requires at least one line item');
      const tx = await req('POST', '/api/v2/transactions/createoradjust', {
        createTransactionModel: {
          companyCode: safeCompany,
          type: 'SalesInvoice',
          code: docCode,
          date: args.date || new Date().toISOString().slice(0, 10),
          customerCode: String(args.customerId || 'anonymous'),
          currencyCode: String(args.currency || 'USD').toUpperCase(),
          commit: true,
          addresses: args.addresses,
          lines,
        },
      });
      assert(
        tx?.code === docCode && tx?.status === 'Committed',
        'Unconfirmed Avalara committed transaction',
      );
      const totalTax = decimal(String(tx.totalTax ?? '0')).toString();
      const totalAmount = decimal(String(tx.totalAmount ?? '0')).toString();
      return confirmed(docCode, {
        provider: 'avalara',
        transaction: {
          id: String(tx.id ?? docCode),
          code: docCode,
          status: 'committed',
          totalTax,
          totalAmount,
          currency: String(tx.currencyCode || args.currency || 'USD').toUpperCase(),
        },
      });
    },

    async void_tax_transaction({ args }) {
      providerMatches(args, 'avalara');
      const docCode = assertSafeId(
        args.transactionId ?? args.transactionReference,
        'Avalara document code',
      );
      const tx = await req(
        'POST',
        `/api/v2/companies/${encodeURIComponent(safeCompany)}/transactions/${encodeURIComponent(docCode)}/void`,
        { code: 'DocVoided' },
      );
      assert(tx?.code === docCode && tx?.status === 'Cancelled', 'Unconfirmed Avalara void');
      return confirmed(docCode, {
        provider: 'avalara',
        transaction: { code: docCode, status: 'voided' },
      });
    },

    ingest_tax_provider_webhook: createAuthenticatedEventRecorder(
      db,
      'avalara',
      { accountId, companyCode: safeCompany, environment },
      (tx, args) => ({
        type: args.eventType,
        object: tx,
        objectId: tx.code || String(tx.id),
      }),
      (eventId, args) => {
        const docCode = assertSafeId(args.objectId || eventId, 'Avalara document code');
        return req(
          'GET',
          `/api/v2/companies/${encodeURIComponent(safeCompany)}/transactions/${encodeURIComponent(docCode)}`,
        );
      },
    ),
  };
}

/**
 * TaxJar live host-effect operations (`commit_tax_transaction`,
 * `void_tax_transaction`, `ingest_tax_provider_webhook`).
 */
export function taxJarHostOperations({
  db,
  apiToken,
  apiBaseUrl = 'https://api.taxjar.com',
  fetchImpl,
}) {
  assert(
    typeof apiToken === 'string' && apiToken.trim().length > 0,
    'A TaxJar API token is required',
  );
  const base = assertHttpsBaseUrl(apiBaseUrl, 'TaxJar API');
  const authHeaders = { authorization: `Bearer ${apiToken.trim()}` };

  const req = (method, endpoint, body) =>
    providerJsonRequest({
      fetchImpl,
      url: `${base}${endpoint}`,
      method,
      headers: authHeaders,
      body,
    });

  return {
    async commit_tax_transaction({ args, commandId }) {
      providerMatches(args, 'taxjar');
      const txId = assertSafeId(args.transactionReference ?? commandId, 'TaxJar transaction ID');
      const amount = decimal(String(args.amount ?? '0')).toString();
      const shipping = decimal(String(args.shipping ?? '0')).toString();
      const salesTax = decimal(String(args.salesTax ?? '0')).toString();
      const payload = {
        transaction_id: txId,
        transaction_date: args.date || new Date().toISOString().slice(0, 10),
        to_country: args.toCountry || 'US',
        to_zip: args.toZip || '',
        to_state: args.toState || '',
        amount: Number(amount),
        shipping: Number(shipping),
        sales_tax: Number(salesTax),
      };
      const response = await req(
        'PUT',
        `/v2/transactions/orders/${encodeURIComponent(txId)}`,
        payload,
      );
      const order = response?.order;
      assert(order?.transaction_id === txId, 'Unconfirmed TaxJar order transaction');
      return confirmed(txId, {
        provider: 'taxjar',
        transaction: {
          id: txId,
          status: 'committed',
          totalAmount: decimal(String(order.amount ?? amount)).toString(),
          totalTax: decimal(String(order.sales_tax ?? salesTax)).toString(),
        },
      });
    },

    async void_tax_transaction({ args }) {
      providerMatches(args, 'taxjar');
      const txId = assertSafeId(
        args.transactionId ?? args.transactionReference,
        'TaxJar transaction ID',
      );
      const response = await req('DELETE', `/v2/transactions/orders/${encodeURIComponent(txId)}`);
      assert(response?.order?.transaction_id === txId, 'Unconfirmed TaxJar void');
      return confirmed(txId, {
        provider: 'taxjar',
        transaction: { id: txId, status: 'voided' },
      });
    },

    ingest_tax_provider_webhook: createAuthenticatedEventRecorder(
      db,
      'taxjar',
      { apiTokenHash: hostEffectDigest(apiToken) },
      (res, args) => {
        const order = res?.order || res;
        return { type: args.eventType, object: order, objectId: order?.transaction_id };
      },
      (eventId, args) => {
        const txId = assertSafeId(args.objectId || eventId, 'TaxJar transaction ID');
        return req('GET', `/v2/transactions/orders/${encodeURIComponent(txId)}`);
      },
    ),
  };
}

/**
 * Operator reconciler for uncertain `kernel_provider_dispatches` claims
 * (`completed_response IS NULL`) left behind by crashes or network timeouts.
 * Queries the upstream provider via readback, signs the `stateset.host-effect.v1`
 * acknowledgement with the provider's Ed25519 key, and settles the row atomically.
 */
export async function reconcileUncertainProviderDispatch({
  db,
  scope,
  tool,
  idempotencyKey,
  signingKey,
  lookupProviderRecord,
}) {
  assert(typeof lookupProviderRecord === 'function', 'lookupProviderRecord callback is required');
  const key = createPrivateKey(signingKey);
  assert(key.asymmetricKeyType === 'ed25519', 'Expected an Ed25519 signing key');
  const scopeDigest = hostEffectDigest(scope);
  const row = db
    .prepare(
      'SELECT command_id, request_digest, completed_response FROM kernel_provider_dispatches WHERE scope_digest=? AND tool=? AND idempotency_key=?',
    )
    .get(scopeDigest, tool, idempotencyKey);
  assert(row, 'No dispatch claim found for reconciliation');
  if (row.completed_response) {
    return { alreadySettled: true, response: JSON.parse(row.completed_response) };
  }
  const outcome = await lookupProviderRecord({
    tool,
    idempotencyKey,
    commandId: row.command_id,
    scope,
  });
  assert(
    outcome?.confirmed === true &&
      typeof outcome.reference === 'string' &&
      SAFE_ID_RE.test(outcome.reference) &&
      outcome.result?.success === true,
    'Provider record did not confirm completion',
  );
  const acknowledgement = {
    protocol: PROTOCOL,
    status: 'completed',
    reference: outcome.reference,
    request_digest: row.request_digest,
    result_digest: hostEffectDigest(outcome.result),
  };
  const signature = sign(
    null,
    Buffer.from(`${PROTOCOL}\n${hostEffectDigest(acknowledgement)}`),
    key,
  ).toString('base64');
  const payload = { acknowledgement, signature, result: outcome.result };
  const serialized = JSON.stringify(payload);
  const update = db
    .prepare(
      'UPDATE kernel_provider_dispatches SET completed_response=? WHERE scope_digest=? AND tool=? AND idempotency_key=? AND request_digest=? AND completed_response IS NULL',
    )
    .run(serialized, scopeDigest, tool, idempotencyKey, row.request_digest);
  assert(update.changes === 1, 'Dispatch claim was concurrently settled');
  return { alreadySettled: false, response: payload };
}

/**
 * Unified operator factory composing live shipping & tax host-effect adapters
 * from operator-owned configuration (never model arguments).
 */
export function createLiveFulfillmentOperations({ db, carrier, tax, fetchImpl }) {
  const operations = {};
  if (carrier) {
    if (carrier.provider === 'easypost') {
      Object.assign(operations, easyPostHostOperations({ db, ...carrier, fetchImpl }));
    } else if (carrier.provider === 'shippo') {
      Object.assign(operations, shippoHostOperations({ db, ...carrier, fetchImpl }));
    } else {
      throw new Error(`Unsupported live carrier host provider: ${carrier.provider}`);
    }
  }
  if (tax) {
    if (tax.provider === 'stripe_tax') {
      Object.assign(operations, stripeTaxHostOperations({ db, ...tax, fetchImpl }));
    } else if (tax.provider === 'avalara') {
      Object.assign(operations, avalaraTaxHostOperations({ db, ...tax, fetchImpl }));
    } else if (tax.provider === 'taxjar') {
      Object.assign(operations, taxJarHostOperations({ db, ...tax, fetchImpl }));
    } else {
      throw new Error(`Unsupported live tax host provider: ${tax.provider}`);
    }
  }
  return operations;
}
