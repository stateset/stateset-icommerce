# stateset-icp-client

[![crates.io](https://img.shields.io/crates/v/stateset-icp-client.svg)](https://crates.io/crates/stateset-icp-client)
[![docs.rs](https://docs.rs/stateset-icp-client/badge.svg)](https://docs.rs/stateset-icp-client)

Rust SDK for the **Intelligent Commerce Protocol (ICP-1.0)**. Mirrors the API surface of
`@stateset/icp-client` (npm) and `icp-client` (PyPI), producing byte-identical RFC 8785
canonical JSON wire bytes verified by the ICP conformance suite.

## Capabilities

- **Agent Identity (`Identity`):** Ed25519 signing + X25519 key agreement with canonical
  `aid:v1:z…` Base58btc derivation from OS RNG or explicit 32-byte seeds.
- **Signed Commerce Intents (`Client`):**
  - `query_inventory` (`inventory.query`)
  - `purchase` (`purchase.create`)
  - `subscribe` (`subscription.create`) and `cancel` (`subscription.cancel`)
  - `return_purchase` (`purchase.return`)
  - `request_quote` (`quote.request`)
  - `payout` (`payout.request`, ICPIP-0004)
  - `register_webhook` (`channel.register`, ICPIP-0005)
- **Dual-Signature Settlement Verification (`settlement`):** Verifies merchant and settler
  signatures over canonical settlement receipts.
- **Inbound Webhook Verification (`verify_webhook`):** Constant-time replay-protected
  signature verification for ICPIP-0005 push channels.
- **Panic-Free Production Code:** Zero production `.unwrap()`, `.expect()`, or `panic!()`
  calls — all protocol, transport, and canonicalization errors return typed `Error`.

## Usage

```toml
[dependencies]
stateset-icp-client = "2.6.0"
```

```rust,no_run
use stateset_icp_client::{Client, Identity};

let identity = Identity::generate();
let client = Client::new("https://merchant.example.com", identity);
println!("Agent ID: {}", client.aid());
```

## Part of StateSet iCommerce

Part of the [StateSet iCommerce](https://github.com/stateset/stateset-icommerce) engine.

## License

MIT OR Apache-2.0
