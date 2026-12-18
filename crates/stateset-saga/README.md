# stateset-saga

[![crates.io](https://img.shields.io/crates/v/stateset-saga.svg)](https://crates.io/crates/stateset-saga)
[![docs.rs](https://docs.rs/stateset-saga/badge.svg)](https://docs.rs/stateset-saga)

Persisted saga coordinator for multi-step StateSet iCommerce orchestrations backed by
PostgreSQL (`stateset-db`).

Enabling this crate pulls in `stateset-db/saga`, which registers the `035_sagas` schema
migration automatically — no extra feature flags are required to get both the coordinator
and its database tables.

## Guarantees & Semantics

- **Fixed step plans:** Saga definitions are fixed before start, steps execute in order,
  and completion requires every declared step.
- **Idempotent retries:** Retrying a committed step returns its stored result. Failed
  handlers persist a failed attempt; `start_saga` resumes a failed saga with its original
  step and provider identities.
- **Durable reverse compensation:** Rollback intent is persisted before external reversal
  work begins. Compensations execute in reverse order with a committed marker after each
  success, and forward execution is permanently disabled once rollback begins.
- **At-least-once external calls:** External provider commits can outlive a crashed
  database transaction; step handlers must pass `SagaStepContext::idempotency_key` for
  forward calls and the supplied compensation UUID for reversals.

## Usage

```toml
[dependencies]
stateset-saga = "2.7.0"
```

```rust,ignore
use stateset_db::PostgresDatabase;
use stateset_saga::{SagaCoordinator, SagaDefinition};

let db = PostgresDatabase::connect("postgres://localhost/stateset").await?;
let coordinator = SagaCoordinator::new(db);
```

## Part of StateSet iCommerce

Built on [`stateset-db`](https://crates.io/crates/stateset-db). Part of the
[StateSet iCommerce](https://github.com/stateset/stateset-icommerce) engine.

## License

MIT OR Apache-2.0
