/**
 * Pluggable Regional Payment Service Provider (PSP) Adapters for Global Ubiquity.
 *
 * Zero-dependency HTTPS checkout session creators using pure BigInt minor-unit
 * conversion (`decimalToMinorUnits`) and pluggable `fetchImpl` / `apiBaseUrl`
 * for offline testing & sandbox execution across all major regional rails:
 *
 * - Mercado Pago (`mercadopago`) — South America / LATAM (Pix, cards, Boleto, OXXO)
 * - Razorpay (`razorpay`) — India (UPI, cards, Netbanking, wallets)
 * - Paystack (`paystack`) — Africa (Nigeria, Ghana, South Africa, Kenya)
 * - M-Pesa Daraja (`mpesa`) — East Africa (Kenya / Tanzania mobile money STK Push)
 * - Toss Payments (`toss_payments`) — South Korea (KRW cards, KakaoPay, Naver Pay)
 * - Tap Payments (`tap_payments`) — Middle East / GCC (Mada, STC Pay, Apple Pay, KNET)
 */

import { decimalToMinorUnits } from './payment-checkout.js';

export const REGIONAL_PAYMENT_ADAPTERS = Object.freeze({
  mercadopago: Object.freeze({
    id: 'mercadopago',
    name: 'Mercado Pago',
    regions: ['latam'],
    currencies: ['BRL', 'MXN', 'ARS', 'CLP', 'COP', 'PEN', 'UYU'],
    webhookHeader: 'x-signature',
    envVars: ['STATESET_MERCADOPAGO_ACCESS_TOKEN'],
  }),
  razorpay: Object.freeze({
    id: 'razorpay',
    name: 'Razorpay',
    regions: ['india'],
    currencies: ['INR'],
    webhookHeader: 'x-razorpay-signature',
    envVars: ['STATESET_RAZORPAY_KEY_ID', 'STATESET_RAZORPAY_KEY_SECRET'],
  }),
  paystack: Object.freeze({
    id: 'paystack',
    name: 'Paystack',
    regions: ['africa'],
    currencies: ['NGN', 'GHS', 'ZAR', 'KES', 'USD'],
    webhookHeader: 'x-paystack-signature',
    envVars: ['STATESET_PAYSTACK_SECRET_KEY'],
  }),
  mpesa: Object.freeze({
    id: 'mpesa',
    name: 'M-Pesa Daraja',
    regions: ['africa'],
    currencies: ['KES', 'TZS'],
    webhookHeader: 'x-stateset-signature-256',
    envVars: ['STATESET_MPESA_ACCESS_TOKEN', 'STATESET_MPESA_SHORTCODE', 'STATESET_MPESA_PASSKEY'],
  }),
  toss_payments: Object.freeze({
    id: 'toss_payments',
    name: 'Toss Payments',
    regions: ['korea'],
    currencies: ['KRW'],
    webhookHeader: 'tosspayments-webhook-signature',
    envVars: ['STATESET_TOSS_SECRET_KEY'],
  }),
  tap_payments: Object.freeze({
    id: 'tap_payments',
    name: 'Tap Payments',
    regions: ['mena'],
    currencies: ['SAR', 'AED', 'KWD', 'BHD', 'OMR', 'QAR', 'EGP'],
    webhookHeader: 'x-tap-signature',
    envVars: ['STATESET_TAP_SECRET_KEY'],
  }),
  alipay: Object.freeze({
    id: 'alipay',
    name: 'Alipay Global / Alipay+',
    regions: ['china', 'sea', 'japan', 'korea'],
    currencies: ['CNY', 'HKD', 'SGD', 'JPY', 'KRW', 'USD'],
    webhookHeader: 'x-alipay-signature',
    envVars: ['STATESET_ALIPAY_CLIENT_ID', 'STATESET_ALIPAY_SECRET_KEY'],
  }),
  wechat_pay: Object.freeze({
    id: 'wechat_pay',
    name: 'WeChat Pay v3',
    regions: ['china', 'sea'],
    currencies: ['CNY', 'HKD', 'USD'],
    webhookHeader: 'wechatpay-signature',
    envVars: ['STATESET_WECHAT_MCH_ID', 'STATESET_WECHAT_APP_ID', 'STATESET_WECHAT_API_V3_KEY'],
  }),
  adyen: Object.freeze({
    id: 'adyen',
    name: 'Adyen Checkout',
    regions: ['eu', 'dach', 'us', 'australia', 'sea', 'latam'],
    currencies: ['EUR', 'GBP', 'USD', 'CHF', 'JPY', 'AUD', 'SGD', 'BRL', 'MXN'],
    webhookHeader: 'x-adyen-hmac-signature',
    envVars: ['STATESET_ADYEN_API_KEY', 'STATESET_ADYEN_MERCHANT_ACCOUNT'],
  }),
  klarna: Object.freeze({
    id: 'klarna',
    name: 'Klarna Payments',
    regions: ['eu', 'dach', 'us', 'australia'],
    currencies: ['EUR', 'SEK', 'NOK', 'DKK', 'GBP', 'CHF', 'USD', 'AUD'],
    webhookHeader: 'klarna-signature',
    envVars: ['STATESET_KLARNA_USERNAME', 'STATESET_KLARNA_PASSWORD'],
  }),
});

export function listRegionalPaymentAdapters() {
  return Object.values(REGIONAL_PAYMENT_ADAPTERS);
}

async function parseJsonResponse(res, providerLabel) {
  const text = await res.text();
  let json = null;
  try {
    json = text ? JSON.parse(text) : null;
  } catch {
    json = null;
  }
  if (!res.ok) {
    const msg =
      json?.message ||
      json?.error?.description ||
      json?.error?.message ||
      json?.errors?.[0]?.description ||
      `${providerLabel} API returned HTTP ${res.status}`;
    throw new Error(msg);
  }
  return json || {};
}

/**
 * Mercado Pago Checkout Pro preference (`POST /checkout/preferences`).
 */
export async function createMercadoPagoPreference({
  accessToken,
  order,
  quote,
  customerEmail = null,
  successUrl,
  cancelUrl,
  notificationUrl = null,
  apiBaseUrl = 'https://api.mercadopago.com',
  fetchImpl = fetch,
}) {
  const token = String(accessToken || '').trim();
  if (!token) throw new Error('Mercado Pago accessToken is required.');
  const currency = String(quote.currency || 'BRL')
    .trim()
    .toUpperCase();
  const dueStr = String(quote.amountDue ?? quote.total ?? '0');
  const amountMinor = decimalToMinorUnits(dueStr, currency);
  if (amountMinor <= 0) throw new Error('Mercado Pago requires a positive amount due.');
  const orderRef = String(order.orderNumber || order.id);

  const payload = {
    external_reference: String(order.id),
    items: [
      {
        id: orderRef,
        title: `Order ${orderRef}`,
        quantity: 1,
        currency_id: currency,
        unit_price: Number(dueStr),
      },
    ],
    ...(customerEmail ? { payer: { email: customerEmail } } : {}),
    back_urls: {
      success: successUrl,
      failure: cancelUrl,
      pending: successUrl,
    },
    auto_return: 'approved',
    ...(notificationUrl ? { notification_url: notificationUrl } : {}),
    metadata: {
      order_id: String(order.id),
      order_number: orderRef,
      source: 'stateset_storefront',
    },
  };

  const res = await fetchImpl(`${String(apiBaseUrl).replace(/\/+$/, '')}/checkout/preferences`, {
    method: 'POST',
    headers: {
      Authorization: `Bearer ${token}`,
      'Content-Type': 'application/json',
    },
    body: JSON.stringify(payload),
    signal: AbortSignal.timeout(10_000),
  });
  const json = await parseJsonResponse(res, 'Mercado Pago');
  const checkoutUrl = json.init_point || json.sandbox_init_point || null;
  if (!json.id || !checkoutUrl) {
    throw new Error('Mercado Pago response missing preference id or init_point.');
  }
  return {
    provider: 'mercadopago',
    sessionId: String(json.id),
    checkoutUrl: String(checkoutUrl),
    amountDue: dueStr,
    amountMinor,
    currency,
  };
}

/**
 * Razorpay India Payment Link (`POST /v1/payment_links`) using exact BigInt paise.
 */
export async function createRazorpayPaymentLink({
  keyId,
  keySecret,
  order,
  quote,
  customerEmail = null,
  customerName = null,
  customerPhone = null,
  callbackUrl = null,
  apiBaseUrl = 'https://api.razorpay.com',
  fetchImpl = fetch,
}) {
  const id = String(keyId || '').trim();
  const secret = String(keySecret || '').trim();
  if (!id || !secret) throw new Error('Razorpay keyId and keySecret are required.');
  const currency = String(quote.currency || 'INR')
    .trim()
    .toUpperCase();
  const dueStr = String(quote.amountDue ?? quote.total ?? '0');
  const amountMinor = decimalToMinorUnits(dueStr, currency);
  if (amountMinor <= 0) throw new Error('Razorpay requires a positive amount due.');
  const orderRef = String(order.orderNumber || order.id);
  const authHeader = `Basic ${Buffer.from(`${id}:${secret}`, 'utf8').toString('base64')}`;

  const payload = {
    amount: amountMinor,
    currency,
    accept_partial: false,
    reference_id: orderRef.slice(0, 40),
    description: `Order ${orderRef}`,
    customer: {
      ...(customerName ? { name: customerName } : {}),
      ...(customerEmail ? { email: customerEmail } : {}),
      ...(customerPhone ? { contact: customerPhone } : {}),
    },
    notes: {
      order_id: String(order.id),
      order_number: orderRef,
      source: 'stateset_storefront',
    },
    ...(callbackUrl ? { callback_url: callbackUrl, callback_method: 'get' } : {}),
  };

  const res = await fetchImpl(`${String(apiBaseUrl).replace(/\/+$/, '')}/v1/payment_links`, {
    method: 'POST',
    headers: {
      Authorization: authHeader,
      'Content-Type': 'application/json',
    },
    body: JSON.stringify(payload),
    signal: AbortSignal.timeout(10_000),
  });
  const json = await parseJsonResponse(res, 'Razorpay');
  if (!json.id || !json.short_url) {
    throw new Error('Razorpay response missing payment link id or short_url.');
  }
  return {
    provider: 'razorpay',
    sessionId: String(json.id),
    checkoutUrl: String(json.short_url),
    amountDue: dueStr,
    amountMinor,
    currency,
  };
}

/**
 * Paystack Africa Transaction Initialize (`POST /transaction/initialize`) using exact minor units.
 */
export async function createPaystackTransaction({
  secretKey,
  order,
  quote,
  customerEmail,
  callbackUrl = null,
  apiBaseUrl = 'https://api.paystack.co',
  fetchImpl = fetch,
}) {
  const key = String(secretKey || '').trim();
  if (!key) throw new Error('Paystack secretKey is required.');
  if (!customerEmail) throw new Error('Paystack requires customerEmail.');
  const currency = String(quote.currency || 'NGN')
    .trim()
    .toUpperCase();
  const dueStr = String(quote.amountDue ?? quote.total ?? '0');
  const amountMinor = decimalToMinorUnits(dueStr, currency);
  if (amountMinor <= 0) throw new Error('Paystack requires a positive amount due.');
  const orderRef = String(order.orderNumber || order.id);

  const payload = {
    email: customerEmail,
    amount: String(amountMinor),
    currency,
    reference: `ss_${orderRef.replace(/[^A-Za-z0-9_-]/g, '')}_${Date.now().toString(36)}`,
    ...(callbackUrl ? { callback_url: callbackUrl } : {}),
    metadata: {
      order_id: String(order.id),
      order_number: orderRef,
      source: 'stateset_storefront',
    },
  };

  const res = await fetchImpl(`${String(apiBaseUrl).replace(/\/+$/, '')}/transaction/initialize`, {
    method: 'POST',
    headers: {
      Authorization: `Bearer ${key}`,
      'Content-Type': 'application/json',
    },
    body: JSON.stringify(payload),
    signal: AbortSignal.timeout(10_000),
  });
  const json = await parseJsonResponse(res, 'Paystack');
  const authUrl = json?.data?.authorization_url || null;
  const ref = json?.data?.reference || null;
  if (!authUrl || !ref) {
    throw new Error('Paystack response missing authorization_url or reference.');
  }
  return {
    provider: 'paystack',
    sessionId: String(ref),
    checkoutUrl: String(authUrl),
    amountDue: dueStr,
    amountMinor,
    currency,
  };
}

/**
 * M-Pesa Daraja Lipa Na M-Pesa STK Push (`POST /mpesa/stkpush/v1/processrequest`).
 */
export async function initiateMpesaStkPush({
  accessToken,
  shortCode,
  passkey,
  phone,
  order,
  quote,
  callbackUrl,
  apiBaseUrl = 'https://api.safaricom.co.ke',
  fetchImpl = fetch,
}) {
  const token = String(accessToken || '').trim();
  const sc = String(shortCode || '').trim();
  const pk = String(passkey || '').trim();
  const msisdn = String(phone || '').replace(/[^0-9]/g, '');
  if (!token || !sc || !pk) {
    throw new Error('M-Pesa accessToken, shortCode, and passkey are required.');
  }
  if (msisdn.length < 10 || msisdn.length > 15) {
    throw new Error('M-Pesa requires an international MSISDN phone number (e.g. 254712345678).');
  }
  const currency = String(quote.currency || 'KES')
    .trim()
    .toUpperCase();
  const dueStr = String(quote.amountDue ?? quote.total ?? '0');
  const wholeAmount = Math.max(1, Math.round(Number(dueStr)));
  const now = new Date();
  const timestamp = [
    now.getUTCFullYear(),
    String(now.getUTCMonth() + 1).padStart(2, '0'),
    String(now.getUTCDate()).padStart(2, '0'),
    String(now.getUTCHours()).padStart(2, '0'),
    String(now.getUTCMinutes()).padStart(2, '0'),
    String(now.getUTCSeconds()).padStart(2, '0'),
  ].join('');
  const password = Buffer.from(`${sc}${pk}${timestamp}`, 'utf8').toString('base64');
  const orderRef = String(order.orderNumber || order.id).slice(0, 12);

  const payload = {
    BusinessShortCode: sc,
    Password: password,
    Timestamp: timestamp,
    TransactionType: 'CustomerPayBillOnline',
    Amount: wholeAmount,
    PartyA: msisdn,
    PartyB: sc,
    PhoneNumber: msisdn,
    CallBackURL: callbackUrl,
    AccountReference: orderRef,
    TransactionDesc: `Order ${orderRef}`,
  };

  const res = await fetchImpl(
    `${String(apiBaseUrl).replace(/\/+$/, '')}/mpesa/stkpush/v1/processrequest`,
    {
      method: 'POST',
      headers: {
        Authorization: `Bearer ${token}`,
        'Content-Type': 'application/json',
      },
      body: JSON.stringify(payload),
      signal: AbortSignal.timeout(10_000),
    },
  );
  const json = await parseJsonResponse(res, 'M-Pesa Daraja');
  return {
    provider: 'mpesa',
    sessionId: String(json.CheckoutRequestID || json.MerchantRequestID || orderRef),
    checkoutUrl: null,
    amountDue: dueStr,
    currency,
    instructions: `M-Pesa STK Push sent to ${msisdn}. Enter your M-Pesa PIN to complete ${currency} ${dueStr}.`,
  };
}

/**
 * Toss Payments Korea Payment Confirm (`POST /v1/payments/confirm`) — zero-decimal KRW.
 */
export async function confirmTossPayment({
  secretKey,
  paymentKey,
  orderId,
  amount,
  currency = 'KRW',
  apiBaseUrl = 'https://api.tosspayments.com',
  fetchImpl = fetch,
}) {
  const key = String(secretKey || '').trim();
  if (!key) throw new Error('Toss Payments secretKey is required.');
  const amountMinor = decimalToMinorUnits(String(amount), currency);
  const authHeader = `Basic ${Buffer.from(`${key}:`, 'utf8').toString('base64')}`;

  const res = await fetchImpl(`${String(apiBaseUrl).replace(/\/+$/, '')}/v1/payments/confirm`, {
    method: 'POST',
    headers: {
      Authorization: authHeader,
      'Content-Type': 'application/json',
    },
    body: JSON.stringify({
      paymentKey: String(paymentKey),
      orderId: String(orderId),
      amount: amountMinor,
    }),
    signal: AbortSignal.timeout(10_000),
  });
  const json = await parseJsonResponse(res, 'Toss Payments');
  return {
    provider: 'toss_payments',
    paymentKey: String(json.paymentKey || paymentKey),
    orderId: String(json.orderId || orderId),
    status: String(json.status || 'DONE'),
    totalAmount: amountMinor,
    currency: String(currency).toUpperCase(),
  };
}

/**
 * Tap Payments Middle East / GCC Charge (`POST /v2/charges`) — supports SAR/AED/KWD/BHD/OMR.
 */
export async function createTapCharge({
  secretKey,
  order,
  quote,
  customerEmail,
  customerFirstName = 'Customer',
  customerLastName = '-',
  redirectUrl,
  postUrl = null,
  apiBaseUrl = 'https://api.tap.company',
  fetchImpl = fetch,
}) {
  const key = String(secretKey || '').trim();
  if (!key) throw new Error('Tap Payments secretKey is required.');
  const currency = String(quote.currency || 'SAR')
    .trim()
    .toUpperCase();
  const dueStr = String(quote.amountDue ?? quote.total ?? '0');
  const amountMinor = decimalToMinorUnits(dueStr, currency);
  if (amountMinor <= 0) throw new Error('Tap Payments requires a positive amount due.');
  const orderRef = String(order.orderNumber || order.id);

  const payload = {
    amount: Number(dueStr),
    currency,
    threeDSecure: true,
    save_card: false,
    description: `Order ${orderRef}`,
    reference: {
      transaction: orderRef,
      order: String(order.id),
    },
    metadata: {
      order_id: String(order.id),
      order_number: orderRef,
      source: 'stateset_storefront',
    },
    customer: {
      first_name: customerFirstName,
      last_name: customerLastName,
      email: customerEmail,
    },
    source: { id: 'src_all' },
    redirect: { url: redirectUrl },
    ...(postUrl ? { post: { url: postUrl } } : {}),
  };

  const res = await fetchImpl(`${String(apiBaseUrl).replace(/\/+$/, '')}/v2/charges`, {
    method: 'POST',
    headers: {
      Authorization: `Bearer ${key}`,
      'Content-Type': 'application/json',
    },
    body: JSON.stringify(payload),
    signal: AbortSignal.timeout(10_000),
  });
  const json = await parseJsonResponse(res, 'Tap Payments');
  const checkoutUrl = json?.transaction?.url || null;
  if (!json.id || !checkoutUrl) {
    throw new Error('Tap Payments response missing charge id or transaction.url.');
  }
  return {
    provider: 'tap_payments',
    sessionId: String(json.id),
    checkoutUrl: String(checkoutUrl),
    amountDue: dueStr,
    amountMinor,
    currency,
  };
}

/**
 * Alipay Global / Alipay+ Cashier Payment (`POST /ams/api/v1/payments/pay`)
 * using exact BigInt minor units.
 */
export async function createAlipayGlobalPayment({
  clientId,
  secretKey,
  order,
  quote,
  redirectUrl,
  notifyUrl = null,
  apiBaseUrl = 'https://open-sea-global.alipay.com',
  fetchImpl = fetch,
}) {
  const cid = String(clientId || '').trim();
  const secret = String(secretKey || '').trim();
  if (!cid || !secret) throw new Error('Alipay clientId and secretKey are required.');
  const currency = String(quote.currency || 'CNY')
    .trim()
    .toUpperCase();
  const dueStr = String(quote.amountDue ?? quote.total ?? '0');
  const amountMinor = decimalToMinorUnits(dueStr, currency);
  if (amountMinor <= 0) throw new Error('Alipay requires a positive amount due.');
  const orderRef = String(order.orderNumber || order.id);

  const payload = {
    productCode: 'CASHIER_PAYMENT',
    paymentRequestId: `ALIPAY-${orderRef}`.slice(0, 64),
    order: {
      referenceOrderId: String(order.id),
      orderDescription: `Order ${orderRef}`,
      orderAmount: {
        currency,
        value: String(amountMinor),
      },
    },
    paymentAmount: {
      currency,
      value: String(amountMinor),
    },
    paymentMethod: {
      paymentMethodType: 'ALIPAY_CN',
    },
    paymentRedirectUrl: redirectUrl,
    ...(notifyUrl ? { paymentNotifyUrl: notifyUrl } : {}),
  };

  const res = await fetchImpl(`${String(apiBaseUrl).replace(/\/+$/, '')}/ams/api/v1/payments/pay`, {
    method: 'POST',
    headers: {
      'Client-Id': cid,
      Authorization: `Bearer ${secret}`,
      'Content-Type': 'application/json',
    },
    body: JSON.stringify(payload),
    signal: AbortSignal.timeout(10_000),
  });
  const json = await parseJsonResponse(res, 'Alipay Global');
  const checkoutUrl = json.normalUrl || json.schemeUrl || json.applinkUrl || null;
  const sessionId = json.paymentId || payload.paymentRequestId;
  if (!checkoutUrl) {
    throw new Error('Alipay Global response missing normalUrl/schemeUrl.');
  }
  return {
    provider: 'alipay',
    sessionId: String(sessionId),
    checkoutUrl: String(checkoutUrl),
    amountDue: dueStr,
    amountMinor,
    currency,
  };
}

/**
 * WeChat Pay v3 Native QR Order (`POST /v3/pay/transactions/native`)
 * returning scannable `code_url` using exact BigInt fen/cents.
 */
export async function createWeChatPayNativeOrder({
  mchId,
  appId,
  apiToken,
  order,
  quote,
  notifyUrl,
  apiBaseUrl = 'https://api.mch.weixin.qq.com',
  fetchImpl = fetch,
}) {
  const merchant = String(mchId || '').trim();
  const app = String(appId || '').trim();
  const token = String(apiToken || '').trim();
  if (!merchant || !app || !token) {
    throw new Error('WeChat Pay requires mchId, appId, and apiToken.');
  }
  if (!notifyUrl) throw new Error('WeChat Pay requires notifyUrl.');
  const currency = String(quote.currency || 'CNY')
    .trim()
    .toUpperCase();
  const dueStr = String(quote.amountDue ?? quote.total ?? '0');
  const amountMinor = decimalToMinorUnits(dueStr, currency);
  if (amountMinor <= 0) throw new Error('WeChat Pay requires a positive amount due.');
  const orderRef = String(order.orderNumber || order.id)
    .replace(/[^A-Za-z0-9_-]/g, '')
    .slice(0, 32);

  const payload = {
    appid: app,
    mchid: merchant,
    description: `Order ${orderRef}`,
    out_trade_no: orderRef,
    notify_url: notifyUrl,
    attach: JSON.stringify({ order_id: String(order.id) }),
    amount: {
      total: amountMinor,
      currency,
    },
  };

  const res = await fetchImpl(
    `${String(apiBaseUrl).replace(/\/+$/, '')}/v3/pay/transactions/native`,
    {
      method: 'POST',
      headers: {
        Authorization: `WECHATPAY2-SHA256-RSA2048 ${token}`,
        Accept: 'application/json',
        'Content-Type': 'application/json',
      },
      body: JSON.stringify(payload),
      signal: AbortSignal.timeout(10_000),
    },
  );
  const json = await parseJsonResponse(res, 'WeChat Pay');
  if (!json.code_url) {
    throw new Error('WeChat Pay response missing code_url.');
  }
  return {
    provider: 'wechat_pay',
    sessionId: orderRef,
    checkoutUrl: String(json.code_url),
    qrPayload: String(json.code_url),
    amountDue: dueStr,
    amountMinor,
    currency,
  };
}

/**
 * Adyen Checkout v71 Sessions (`POST /v71/sessions`) using exact BigInt minor units.
 */
export async function createAdyenCheckoutSession({
  apiKey,
  merchantAccount,
  order,
  quote,
  returnUrl,
  countryCode = 'NL',
  apiBaseUrl = 'https://checkout-test.adyen.com',
  fetchImpl = fetch,
}) {
  const key = String(apiKey || '').trim();
  const account = String(merchantAccount || '').trim();
  if (!key || !account) throw new Error('Adyen apiKey and merchantAccount are required.');
  const currency = String(quote.currency || 'EUR')
    .trim()
    .toUpperCase();
  const dueStr = String(quote.amountDue ?? quote.total ?? '0');
  const amountMinor = decimalToMinorUnits(dueStr, currency);
  if (amountMinor <= 0) throw new Error('Adyen requires a positive amount due.');
  const orderRef = String(order.orderNumber || order.id);

  const payload = {
    merchantAccount: account,
    amount: {
      currency,
      value: amountMinor,
    },
    reference: String(order.id),
    returnUrl,
    countryCode: String(countryCode || 'NL').toUpperCase(),
    metadata: {
      order_id: String(order.id),
      order_number: orderRef,
      source: 'stateset_storefront',
    },
  };

  const res = await fetchImpl(`${String(apiBaseUrl).replace(/\/+$/, '')}/v71/sessions`, {
    method: 'POST',
    headers: {
      'X-API-Key': key,
      'Content-Type': 'application/json',
    },
    body: JSON.stringify(payload),
    signal: AbortSignal.timeout(10_000),
  });
  const json = await parseJsonResponse(res, 'Adyen');
  if (!json.id || !json.sessionData) {
    throw new Error('Adyen response missing session id or sessionData.');
  }
  return {
    provider: 'adyen',
    sessionId: String(json.id),
    sessionData: String(json.sessionData),
    checkoutUrl: json.url ? String(json.url) : null,
    amountDue: dueStr,
    amountMinor,
    currency,
  };
}

/**
 * Klarna Payments Session (`POST /payments/v1/sessions`) using exact BigInt minor units.
 */
export async function createKlarnaPaymentSession({
  username,
  password,
  order,
  quote,
  purchaseCountry = 'DE',
  locale = 'de-DE',
  returnUrl = null,
  apiBaseUrl = 'https://api.playground.klarna.com',
  fetchImpl = fetch,
}) {
  const user = String(username || '').trim();
  const pass = String(password || '').trim();
  if (!user || !pass) throw new Error('Klarna username and password are required.');
  const currency = String(quote.currency || 'EUR')
    .trim()
    .toUpperCase();
  const dueStr = String(quote.amountDue ?? quote.total ?? '0');
  const amountMinor = decimalToMinorUnits(dueStr, currency);
  if (amountMinor <= 0) throw new Error('Klarna requires a positive amount due.');
  const orderRef = String(order.orderNumber || order.id);
  const authHeader = `Basic ${Buffer.from(`${user}:${pass}`, 'utf8').toString('base64')}`;

  const payload = {
    acquiring_channel: 'ECOMMERCE',
    intent: 'buy',
    purchase_country: String(purchaseCountry || 'DE').toUpperCase(),
    purchase_currency: currency,
    locale,
    order_amount: amountMinor,
    order_tax_amount: 0,
    merchant_reference1: String(order.id),
    merchant_reference2: orderRef,
    order_lines: [
      {
        name: `Order ${orderRef}`,
        quantity: 1,
        unit_price: amountMinor,
        tax_rate: 0,
        total_amount: amountMinor,
        total_tax_amount: 0,
      },
    ],
    ...(returnUrl ? { merchant_urls: { confirmation: returnUrl } } : {}),
  };

  const res = await fetchImpl(`${String(apiBaseUrl).replace(/\/+$/, '')}/payments/v1/sessions`, {
    method: 'POST',
    headers: {
      Authorization: authHeader,
      'Content-Type': 'application/json',
    },
    body: JSON.stringify(payload),
    signal: AbortSignal.timeout(10_000),
  });
  const json = await parseJsonResponse(res, 'Klarna');
  if (!json.session_id || !json.client_token) {
    throw new Error('Klarna response missing session_id or client_token.');
  }
  return {
    provider: 'klarna',
    sessionId: String(json.session_id),
    clientToken: String(json.client_token),
    checkoutUrl: json.redirect_url ? String(json.redirect_url) : null,
    amountDue: dueStr,
    amountMinor,
    currency,
  };
}
