# Governed host effects

A strict agent needs an explicit `host.<tool>` capability, a matching command policy, a tenant and a store. Each host command binds its validated arguments and operator configuration to the native command receipt. A preview may inspect resources to describe the effect. Apply first claims the command in the database. Only the holder of the claim can invoke the configured operation and submit its outcome. Retrying the same envelope retrieves its receipt. An interrupted or ambiguous external operation requires reconciliation against the original provider reference and idempotency key.

## Operator configuration

Pass `--kernel-host-effects path/to/host-effects.json` alongside the policy, principal and store ID. Keep the endpoint, verification key and credential environment variable under operator control. This example scopes payment intent creation to one Stripe provider and currency.

```json
{
  "commands": {
    "create_payment_intent": {
      "provider": "stripe-store-a",
      "bindings": { "currency": "USD" }
    }
  },
  "providers": {
    "stripe-store-a": {
      "id": "stripe-store-a",
      "url": "https://payments.example.com/kernel-effects",
      "publicKey": "-----BEGIN PUBLIC KEY-----\n...\n-----END PUBLIC KEY-----",
      "tokenEnv": "STORE_A_PAYMENTS_TOKEN"
    }
  }
}
```

The principal must have `host.create_payment_intent`. Add a policy rule for that exact command with `required_capabilities` containing the same value and the permitted tenant/store IDs. Use an exact decimal string for a monetary argument. The host rejects input that differs from an operator binding. A webhook secret, API key, database handle or kernel identity belongs in the operator environment.

## Implementing a payment provider

The CLI exports a Fetch-compatible provider handler and operations for the existing Stripe live rail. Mount the handler behind HTTPS on the approved route. Provision a dedicated Stripe account or restricted API key for this tenant and store. The example mounts no listener and sends no payment on startup.

```javascript
import Database from 'better-sqlite3';
import { Commerce } from '@stateset/embedded';
import { StripeLiveRail } from '@stateset/cli/adapters/stripe';
import {
  createHostProviderHandler,
  stripeHostOperations,
} from '@stateset/cli/kernel-host-provider';

const commerce = new Commerce('/srv/store-a/commerce.db');
const rail = new StripeLiveRail({
  commerce,
  store: '/srv/store-a/stripe.db',
  config: { apiKey: process.env.STORE_A_STRIPE_API_KEY },
});
export const handleEffect = createHostProviderHandler({
  providerId: 'stripe-store-a',
  scope: { principal: 'agent:billing', tenant: 'tenant:a', store: 'store:a' },
  token: process.env.STORE_A_PAYMENTS_TOKEN,
  signingKey: process.env.STORE_A_RECEIPT_PRIVATE_KEY_PEM,
  db: new Database('/srv/store-a/provider-dispatches.db'),
  operations: stripeHostOperations(rail),
});
```

The request contains `tool`, `scope`, `command_id`, `idempotency_key`, `args` and the approved public `intent`. The handler checks its fixed scope, bearer credential and command registration. It claims the dispatch in durable SQLite before invoking the rail, forwards idempotency and records a signed acknowledgement after verifying the resulting provider and local payment records. The signature binds the SHA-256 digests of the complete request and result, the provider reference, protocol version and completion status. For example, creating a payment intent can succeed with Stripe status `requires_capture`. Capturing it requires Stripe to report `succeeded`.

An external operation registration exposes a single reviewed tool. It receives the validated arguments and dispatch identity and must return `{confirmed:true, reference, result}` only after checking authoritative state. A queued request, missing record or failed call cannot confirm a completed transfer. Unregistered commands, an unavailable receiver, a scope mismatch or an invalid signature cannot produce successful receipts. Unknown outcomes retain their claim across restarts. The native receipt carries a public reference and digests. Keep end-user details out of provider references.

### Recovering a Stripe capture or refund

Use a persistent rail store per account and store. The default in-memory store loses recovery records when the process stops. Keep the underlying commerce database, the rail store and the host dispatch log together across restarts.

The rail supports full captures and partial or full refunds. It rejects a partial capture before dispatch because the native payment record would mark the full authorization as paid. For a remaining-balance refund, omit the amount on every retry. Switching between an explicit amount and an omitted amount changes the request.

| Recorded outcome | Recovery behavior |
| --- | --- |
| Completed operation | The original key and request return the stored response, including the original amount. |
| Provider success recorded, local work interrupted | Repeating the same rail request resumes local payment and journal writes using the original provider IDs. |
| Provider object pending | The same rail request retrieves the original object and checks its identity, amount and currency. A different key cannot send a competing settlement. |
| Dispatch uncertain or response inconsistent | Stop and reconcile with the provider. Preserve both claims. Do not send a replacement request or delete the operation record. |
| Definitive provider refusal | Confirm the refusal, correct the request and use a new key. |

The signed host handler has a separate dispatch claim. Replaying a request directly against the rail does not resolve a host claim. Use `reconcileUncertainProviderDispatch` from `@stateset/cli/kernel-host-provider` with the original scope, tool and key. Its operator-supplied `lookupProviderRecord` must confirm the account, payment intent, provider operation, exact amount and local journal before signing a completion. This helper settles only the host record. A rail dispatch with no saved provider response stays blocked for manual reconciliation. A missing provider response alone cannot establish whether funds moved.

## Deployment inventory

The 180 governed host commands have three delivery paths. The endpoint supplies adapters for 151. Another 17 use signed provider implementations supplied by the package. These cover six payment operations, three shipping operations, three tax operations and five on-chain escrow operations. The escrow integration uses `agentReceiptHostOperations` with the deployed OrderEscrow address, expected chain ID, accepted token and the applicable buyer, seller or operator signer. Yield distribution additionally requires an allowlist of recipients.

The following 12 commands require a deployed, operator-implemented operation on a signed provider. Each registration needs store-specific credentials, access to authoritative state and a way to verify completion.

| Commands                                                    | Provider prerequisites                                                                                                       |
| ----------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| `a2a_dispute_resolver_tick`, `a2a_escrow_process_all`       | An authorized dispute resolver and escrow executor with access to the delegated cases, evidence and settlement records.      |
| `a2a_marketplace_auto_award`, `a2a_marketplace_maintenance` | A funded marketplace service with authority over the applicable RFQs, winning quotes and award records.                      |
| `a2a_notification_retry_all`, `a2a_replay_notification`     | The scoped delivery queue, original signed notifications, allowed destinations and delivery acknowledgements.                |
| `a2a_saga_cancel`, `a2a_saga_execute`                       | A persisted saga coordinator with the approved payment and compensation handlers.                                            |
| `a2a_sla_enforce`, `a2a_sla_enforce_all`                    | An SLA enforcer with access to scoped service agreements, measured breaches and penalty records.                             |
| `agent_receipt_purchase`, `agent_receipt_request_payout`    | The provisioned VES purchase/checkout stack or a payout bridge with the correct wallet, settlement network and banking rail. |

From the repository root, run `node --test cli/test/unit/kernel-host-catalog.test.js` to verify the deployment inventory, unsigned/unconfigured refusal, durable scoped records and provider acknowledgements. The `hostAdapterDelivery` export in `cli/src/kernel-host-catalog.js` derives these counts from registered endpoint and provider families.

### Running scheduled work

Loop and schedule commands persist job definitions in the scope's SQLite store. Run a separate operator worker alongside the strict MCP endpoint. Supply a connected MCP SDK client for the same principal, tenant and store, and a SQLite handle to the same file. Each occurrence invokes its child with a stable idempotency key. Revocation and approvals are evaluated again when an occurrence runs.

```js
import { createHostScheduleWorker } from '@stateset/cli/kernel-host-provider';

const worker = createHostScheduleWorker({ db, scope, client });
await worker.runDue({ limit: 100 });
```

Call `runDue` on the worker's polling interval. Outstanding leases survive worker and endpoint restarts. A job with an unresolved child remains available for reconciliation. A read-only endpoint or an endpoint missing the child's grant cannot complete a scheduled mutation.

## Local dependencies

| Operation                                                        | Operator resource                                                                                                                                                                                                                                                                                                                                                                                       |
| ---------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Payment links and checkout                                       | The scoped commerce store. Converting a link also requires the child order/payment grants. Crypto settlement requires an authorized receiving wallet and transfer provider.                                                                                                                                                                                                                             |
| Policy files, backups, restores and imports                      | Absolute `fileRoots.input` and/or `fileRoots.output` directories. Only regular files within the authorized root are accepted. Inputs, including the restore manifest, are bound by content hash.                                                                                                                                                                                                        |
| Exports and compliance reports                                   | A private `fileRoots.reports` directory, or the default report directory next to the store file. The receipt exposes the artifact path, size and SHA-256 as applicable.                                                                                                                                                                                                                                 |
| WASM connectors                                                  | A private `connectors.home`, bound identity, key ID and `signingKeyEnv`. Installed execution requires a verified and certified module, sufficient safety score and an entry in `allowedActions` formatted `connectorId@version:action`.                                                                                                                                                                 |
| Sync and managed agent keys                                      | A scoped `sync.projectRoot` containing the private `.stateset/sync.json` and key storage. The agent, tenant and store must match the kernel scope. The existing sequencer is required for synchronization.                                                                                                                                                                                              |
| A2A records, agent rules, vector operations and circuit breakers | The existing services for the endpoint’s store and, where the operation acts for a wallet, an operator-bound agent wallet.                                                                                                                                                                                                                                                                              |
| Incoming webhook configuration                                   | Import `WebhookServer` and `webhookHostOperations` from `@stateset/cli/kernel-host-provider`. Pass a dedicated listener, SQLite handle, stable `listenerId` and a `sources` map keyed by tool name. Each source supplies an `id` and `secretEnv`. Await the factory before starting the listener so it can restore previously registered sources. Mount the returned operations on the signed provider. |
| External gateways, chains and specialized automation             | A scoped deployed provider with the corresponding command implementation and credentials, or the applicable bundled local adapter. The command inventory alone does not provision those dependencies.                                                                                                                                                                                                   |

## Governed imports

`import_csv`, `import_json`, `import_shopify_data`, `import_shopify_shadow_data` and `import_woocommerce_data` create records through the endpoint's ordinary governed tools. Grant the parent capability, `integration_mappings.bulk_upsert`, and the entity capabilities for the selected source collections. Expose the corresponding tool domains in the MCP profile. For customers alone these are `customers.create` and the `customers`, `import` and `integration-mappings` domains.

For a file import, configure `fileRoots.input` and specify a path below it. The driver verifies the file hash against the authorized intent. Generic CSV and JSON use StateSet fields such as `id`, `firstName`, `lastName` and `email`. Shopify CSV accepts its usual export headings, including `Id`, `First Name`, `Last Name` and `Email`. JSON accepts a single selected entity array or an object with the selected plural collection names. Decimal amounts use strings. For remote imports configure the store and the environment variables holding its read credentials in the operator's host effects file.

```json
{
  "fileRoots": { "input": "./imports" },
  "imports": {
    "shopify": {
      "shopDomain": "example.myshopify.com",
      "apiVersion": "2026-01",
      "accessTokenEnv": "SHOPIFY_READ_TOKEN"
    },
    "woocommerce": {
      "siteUrl": "https://shop.example.com",
      "consumerKeyEnv": "WOO_READ_KEY",
      "consumerSecretEnv": "WOO_READ_SECRET"
    }
  },
  "commands": {
    "import_woocommerce_data": {
      "allowedUrls": ["https://shop.example.com"]
    }
  }
}
```

A preview validates the selected source and projects creates and skips. Remote previews issue authenticated reads. On an apply-enabled endpoint, set `dryRun: false` to write. Shopify shadow imports also require `applyWrites: true`. For example, call `import_csv` with `{"filePath":"customers.csv","platform":"shopify","entityType":"customers","dryRun":false}` and a stable MCP idempotency key. A subsequent incremental job skips mapped records even when it has a new parent key. `import_status` reports the latest observed terminal receipt in the session. `list_id_mappings` returns the scoped internal IDs and external-ID digests.

Each source row creates its native entity and records its source ID through a separate governed mapping command. The import preserves observed remote statuses as source mapping fields. Shipment imports create local manifests and retain the remote status separately. Shopify inventory imports sum the observed location levels into the SKU's opening balance and retain each source location level with its mapping. Order line totals must reproduce the source order total exactly. Each posted child has its own receipt. A later failure preserves these receipts and produces a partial or uncertain outcome for operator reconciliation.
