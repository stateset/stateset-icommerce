# Checkout.com Adapter

Checkout.com payment processing, multi-acquirer card routing, and real-time webhook sync for StateSet iCommerce.

## Surfaces

| Layer | Symbol / Entrypoint |
|-------|---------------------|
| Rust engine (`stateset-embedded`) | `CheckoutComProvider` implementing `PaymentProvider` |
| Node / Python / Go bindings | `payments.routeCard` (`provider: 'checkout_com'`) |
| CLI adapter registry | `getAdapter('checkout-com', config)` (aliases: `'checkout.com'`, `'checkout_com'`), `@stateset/cli/adapters/checkout-com` |
| MCP payment providers | `providerId: 'checkout-com'` in `list_payment_providers`, `create_payment_intent`, `ingest_payment_provider_webhook` |
| ICP merchant reconciliation | `createCheckoutComPaymentLookup` in `icp-handler/src/checkout-com-payment.mjs` |
| Storefront hosted card fields | `checkout_com` via Checkout.com Frames v2 + `verifyCardAccount` + `verify:providers` |
| Standalone webhook server | `stateset-webhooks --checkout-com-secret ...` (`POST /webhooks/checkout-com`) |

## Rust (`stateset-embedded`)

```rust
use stateset_embedded::{CheckoutComProvider, Commerce, PaymentProvider};

let provider = CheckoutComProvider::new(std::env::var("CHECKOUT_COM_SECRET_KEY")?, true)?
    .with_processing_channel_id("pc_your_channel")?;

let auth = commerce
    .payments()
    .authorize_with_provider(payment.id, &provider, Some("tok_...".into()))?;
```

`CheckoutComProvider` supports manual capture (`capture: false`), `lookup_authorization`,
`lookup_owned_authorization`, `capture` / `capture_full`, `void`, `refund`, `lookup_refund`,
and `CheckoutComProvider::verify_webhook_signature(...)`.

## Node.js / CLI Adapter

```javascript
import { getAdapter } from '@stateset/cli/adapters';

const cko = await getAdapter('checkout-com', {
  secretKey: process.env.CHECKOUT_COM_SECRET_KEY,
  processingChannelId: process.env.CHECKOUT_COM_CHANNEL_ID,
  webhookSecret: process.env.CHECKOUT_COM_WEBHOOK_SECRET,
  sandbox: true,
});

const payment = await cko.requestPayment(
  cko.mapFromStateSet('payment', {
    amount: '49.99',
    currency: 'USD',
    token: 'tok_...',
    orderId: 'ord_123',
  }),
  { idempotencyKey: 'ord_123_auth' },
);
```

## Webhooks (`Cko-Signature`)

```bash
export CHECKOUT_COM_WEBHOOK_SECRET=your_signature_key
stateset-webhooks --checkout-com-secret "$CHECKOUT_COM_WEBHOOK_SECRET" --port 3000
```

Configure Checkout.com to deliver events to `https://your-domain.com/webhooks/checkout-com`.
Every request is verified using timing-safe HMAC-SHA256 over the raw body against the `Cko-Signature` header.

### Supported Events

`payment_approved`, `payment_captured`, `payment_capture_declined`, `payment_paid`,
`payment_pending`, `payment_declined`, `payment_voided`, `payment_void_declined`,
`payment_canceled`, `payment_expired`, `payment_refunded`, `payment_refund_declined`,
`dispute_received`, `dispute_won`, `dispute_lost`, `dispute_canceled`.


## Deterministic Migration (`stateset-migrate`)

Import Checkout.com JSON exports (`customers.json`, `payments.json`,
`actions.json`, `refunds.json`) with exact currency-aware minor-unit
conversion and idempotent re-runs via `IdMapStore`:

```bash
# Preview against an in-memory store (no writes)
stateset-migrate checkout-com --from ./cko-export --db ./store.db

# Apply to store
stateset-migrate checkout-com --from ./cko-export --db ./store.db --apply
```

## Live-Rail Webhook Server & MCP Configuration

Start the webhook server with durable SQLite inbox and double-entry GL posting:

```bash
CHECKOUT_COM_WEBHOOK_SECRET=whsec_... \
  stateset-webhooks --db ./store.db --live-rail --apply --port 3000
```

Agents with `--apply` enabled can also configure the webhook source via the
`configure_checkout_com_webhooks` MCP tool (`import` domain).
