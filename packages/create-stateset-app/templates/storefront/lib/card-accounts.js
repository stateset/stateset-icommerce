// Read on the server only. Return browser configuration through publicCardAccount.
export function cardAccounts(env) {
  const input = JSON.parse(env.STATESET_CARD_ACCOUNTS_JSON || '[]');
  const seen = new Set();
  if (!Array.isArray(input) || !input.length)
    throw new Error('Configure at least one card processor account');
  return input.map((entry) => {
    const {
      account,
      provider,
      secretEnv,
      publicKey,
      location,
      merchantAccount,
      livePrefix,
      processingChannelId,
      returnUrl,
      sandbox = true,
      currencies,
      methods = ['credit_card'],
      available = true,
    } = entry;
    if (
      !/^[a-z0-9][a-z0-9_-]{0,47}$/.test(account || '') ||
      seen.has(account) ||
      typeof secretEnv !== 'string' ||
      !/^[A-Z][A-Z0-9_]+$/.test(secretEnv) ||
      !env[secretEnv] ||
      !Array.isArray(currencies) ||
      !currencies.length ||
      !currencies.every((code) => /^[A-Z]{3}$/.test(code)) ||
      !Array.isArray(methods) ||
      !methods.length ||
      !methods.every((method) => ['credit_card', 'debit_card'].includes(method)) ||
      typeof available !== 'boolean' ||
      typeof sandbox !== 'boolean'
    )
      throw new Error('Invalid card account configuration');
    if (provider === 'stripe') {
      if (
        !/^pk_(test|live)_[a-zA-Z0-9]+$/.test(publicKey) ||
        !/^sk_(test|live)_[a-zA-Z0-9]+$/.test(env[secretEnv]) ||
        publicKey.split('_')[1] !== env[secretEnv].split('_')[1]
      )
        throw new Error('Configure matching Stripe account keys');
    } else if (provider === 'square') {
      if (
        !/^(sandbox-)?sq0idp-[a-zA-Z0-9_-]+$/.test(publicKey || '') ||
        !/^[a-zA-Z0-9_-]+$/.test(location || '') ||
        publicKey.startsWith('sandbox-') !== sandbox
      )
        throw new Error('Configure the Square application ID, location and environment');
    } else if (provider === 'checkout_com') {
      if (
        !/^pk_(sbox_|test_)?[a-zA-Z0-9_-]+$/.test(publicKey || '') ||
        (processingChannelId !== undefined && !/^[a-zA-Z0-9_-]+$/.test(processingChannelId || ''))
      )
        throw new Error('Configure valid Checkout.com keys and processing channel');
    } else if (provider === 'adyen') {
      if (
        !/^(test|live)_[a-zA-Z0-9]+$/.test(publicKey || '') ||
        publicKey.startsWith('test_') !== sandbox ||
        !/^[a-zA-Z0-9_-]+$/.test(merchantAccount || '') ||
        (!sandbox && !/^[a-zA-Z0-9-]+$/.test(livePrefix || ''))
      )
        throw new Error('Configure matching Adyen client key, merchant account and environment');
    } else {
      throw new Error('Configure a supported card processor (stripe, square, checkout_com, adyen)');
    }
    seen.add(account);
    return {
      account,
      provider,
      publicKey,
      secret: env[secretEnv],
      location,
      merchantAccount,
      livePrefix,
      processingChannelId,
      returnUrl,
      sandbox,
      currencies,
      methods,
      available,
    };
  });
}

export function publicCardAccount({
  account,
  provider,
  publicKey,
  location,
  merchantAccount,
  processingChannelId,
  sandbox,
}) {
  return {
    account,
    provider,
    publicKey,
    ...(provider === 'square' && { location, sandbox }),
    ...(provider === 'checkout_com' && {
      sandbox,
      ...(processingChannelId && { processingChannelId }),
    }),
    ...(provider === 'adyen' && { merchantAccount, sandbox }),
  };
}

// Provider account lookups authenticate configuration before a separate test sale.
export async function verifyCardAccount(account, fetcher = fetch) {
  if (!['stripe', 'square', 'checkout_com', 'adyen'].includes(account.provider)) {
    throw new Error('Unknown card processor');
  }
  if (account.provider === 'checkout_com') {
    const origin = account.sandbox
      ? 'https://api.sandbox.checkout.com'
      : 'https://api.checkout.com';
    const response = await fetcher(origin + '/payments?limit=1', {
      headers: { Authorization: 'Bearer ' + account.secret, Accept: 'application/json' },
      redirect: 'error',
      cache: 'no-store',
      signal: AbortSignal.timeout(12000),
    });
    if (!response.ok)
      throw new Error('checkout_com account lookup returned HTTP ' + response.status);
    const body = await response.json();
    if (!body || typeof body !== 'object')
      throw new Error('Checkout.com returned an incomplete response');
    return {
      account: account.account,
      provider: 'checkout_com',
      mode: account.sandbox ? 'sandbox' : 'live',
      evidence: 'provider',
      settlementVerified: false,
      identity: account.processingChannelId || account.account,
      chargesEnabled: true,
    };
  }
  if (account.provider === 'adyen') {
    if (!account.merchantAccount) throw new Error('Adyen merchantAccount is required');
    if (!account.sandbox && !/^[a-zA-Z0-9-]+$/.test(account.livePrefix || '')) {
      throw new Error('Adyen live mode requires livePrefix');
    }
    const origin = account.sandbox
      ? 'https://checkout-test.adyen.com/v71'
      : `https://${account.livePrefix}-checkout-live.adyenpayments.com/checkout/v71`;
    const response = await fetcher(origin + '/paymentMethods', {
      method: 'POST',
      headers: {
        'X-API-Key': account.secret,
        'Content-Type': 'application/json',
        Accept: 'application/json',
      },
      body: JSON.stringify({ merchantAccount: account.merchantAccount }),
      redirect: 'error',
      cache: 'no-store',
      signal: AbortSignal.timeout(12000),
    });
    if (!response.ok) throw new Error('adyen account lookup returned HTTP ' + response.status);
    const body = await response.json();
    if (!Array.isArray(body?.paymentMethods))
      throw new Error('Adyen returned an incomplete paymentMethods list');
    return {
      account: account.account,
      provider: 'adyen',
      mode: account.sandbox ? 'sandbox' : 'live',
      evidence: 'provider',
      settlementVerified: false,
      identity: account.merchantAccount,
      chargesEnabled: body.paymentMethods.length > 0,
    };
  }
  const square = account.provider === 'square';
  const origin = account.sandbox
    ? 'https://connect.squareupsandbox.com'
    : 'https://connect.squareup.com';
  const url = square
    ? origin + '/v2/locations/' + encodeURIComponent(account.location)
    : 'https://api.stripe.com/v1/account';
  const headers = {
    Authorization: 'Bearer ' + account.secret,
    ...(square && { 'Square-Version': '2025-10-16' }),
  };
  const response = await fetcher(url, {
    headers,
    redirect: 'error',
    cache: 'no-store',
    signal: AbortSignal.timeout(12000),
  });
  if (!response.ok)
    throw new Error(account.provider + ' account lookup returned HTTP ' + response.status);
  const body = await response.json();
  const mode = square
    ? account.sandbox
      ? 'sandbox'
      : 'live'
    : account.secret.startsWith('sk_test_')
      ? 'sandbox'
      : 'live';
  const common = {
    account: account.account,
    provider: account.provider,
    mode,
    evidence: 'provider',
    settlementVerified: false,
  };
  if (!square) {
    if (!/^acct_[A-Za-z0-9]+$/.test(body.id || '') || typeof body.charges_enabled !== 'boolean')
      throw new Error('Stripe returned an incomplete account');
    return { ...common, identity: body.id, chargesEnabled: body.charges_enabled };
  }
  const location = body.location;
  if (!location || location.id !== account.location || !location.merchant_id || !location.currency)
    throw new Error('Square returned a different or incomplete merchant location');
  return {
    ...common,
    identity: location.merchant_id + '/' + location.id,
    currency: location.currency,
    chargesEnabled:
      location.status === 'ACTIVE' &&
      Array.isArray(location.capabilities) &&
      location.capabilities.includes('CREDIT_CARD_PROCESSING'),
  };
}
