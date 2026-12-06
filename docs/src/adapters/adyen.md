# Adyen Adapter

Adyen Checkout API v71 payment processing, card routing, and real-time HMAC-verified webhook sync for StateSet iCommerce.

## Surfaces

| Layer | Symbol / Entrypoint |
|-------|---------------------|
| Rust engine (`stateset-embedded`) | `AdyenProvider` implementing `PaymentProvider` |
| Node / Python / Go bindings | `payments.routeCard` (`provider: 'adyen'`) |
| CLI adapter registry | `getAdapter('adyen', config)`, `@stateset/cli/adapters/adyen` |
| MCP payment providers | `providerId: 'adyen'` in `list_payment_providers`, `create_payment_intent`, `ingest_payment_provider_webhook` |
| ICP merchant reconciliation | `createAdyenPaymentLookup` in `icp-handler/src/adyen-payment.mjs` |
| Storefront hosted card fields | `adyen` via Adyen Web Components + `verifyCardAccount` + `verify:providers` |
| Standalone webhook server | `stateset-webhooks --adyen-hmac-key ...` (`POST /webhooks/adyen`) |

## Rust (`stateset-embedded`)

```rust
use stateset_embedded::{AdyenProvider, Commerce};

let provider = AdyenProvider::new(
    std::env::var("ADYEN_API_KEY")?,
    "YourMerchantAccount",
    true, // sandbox; for live pass false + .with_live_prefix("1797a841fbb37ca7-YourCompany")?
)?;

let auth = commerce.payments().authorize_with_provider(
    payment.id,
    &provider,
    Some(r#"{"type":"scheme","encryptedCardNumber":"adyenjs_..."}"#.into()),
)?;
```

`AdyenProvider` refuses raw unencrypted card numbers (enforcing Adyen encrypted card payloads
or `storedPaymentMethodId`), sends `additionalData.manualCapture = "true"`, supports
`capture` / `capture_full`, `refund`, `cancel`, `submit_details` (3DS2/redirect completion),
and `AdyenProvider::verify_webhook_hmac(...)`.

## Node.js / CLI Adapter

```javascript
import { getAdapter } from '@stateset/cli/adapters';

const adyen = await getAdapter('adyen', {
  apiKey: process.env.ADYEN_API_KEY,
  merchantAccount: process.env.ADYEN_MERCHANT_ACCOUNT,
  hmacKey: process.env.ADYEN_HMAC_KEY,
  sandbox: true,
});

const result = await adyen.createPayment(
  adyen.mapFromStateSet('payment', {
    amount: '49.99',
    currency: 'EUR',
    orderId: 'ord_123',
    paymentMethod: { type: 'scheme', storedPaymentMethodId: 'stored_pm_1' },
  }),
  { idempotencyKey: 'ord_123_auth' },
);
```

## Webhooks (HMAC-SHA256 Notification Verification)

```bash
export ADYEN_HMAC_KEY=44782DEF547AAA06C910C43932B1EB0C71FC68D9D0C057550C48EC2ACF6BA056
stateset-webhooks --adyen-hmac-key "$ADYEN_HMAC_KEY" --port 3000
```

Configure Adyen Standard Webhooks to deliver to `https://your-domain.com/webhooks/adyen`.
Every `NotificationRequestItem` in the envelope is verified against Adyen's canonical
escaped HMAC-SHA256 signing string using timing-safe comparison, and accepted payloads
return `{ "notificationResponse": "[accepted]" }`.

### Supported `eventCode` Values

`AUTHORISATION`, `CAPTURE`, `CAPTURE_FAILED`, `CANCELLATION`, `CANCEL_OR_REFUND`,
`REFUND`, `REFUND_FAILED`, `REFUNDED_REVERSED`, `CHARGEBACK`, `CHARGEBACK_REVERSED`,
`NOTIFICATION_OF_CHARGEBACK`, `NOTIFICATION_OF_FRAUD`, `PAYOUT_THIRDPARTY`,
`PAYOUT_DECLINE`, `PAYOUT_EXPIRE`.


## Deterministic Migration (`stateset-migrate`)

Import Adyen JSON exports (`customers.json` / `shoppers.json`, `payments.json`,
`notifications.json` / `webhooks.json`, `refunds.json`) with exact
currency-aware minor-unit conversion and idempotent re-runs via `IdMapStore`:

```bash
# Preview against an in-memory store (no writes)
stateset-migrate adyen --from ./adyen-export --db ./store.db

# Apply to store
stateset-migrate adyen --from ./adyen-export --db ./store.db --apply
```

## Live-Rail Webhook Server & MCP Configuration

Start the webhook server with canonical HMAC verification, `[accepted]`
responses, durable SQLite inbox, and double-entry GL posting:

```bash
ADYEN_HMAC_KEY=00112233... \
  stateset-webhooks --db ./store.db --live-rail --apply --port 3000
```

Agents with `--apply` enabled can also configure the webhook source via the
`configure_adyen_webhooks` MCP tool (`import` domain).
