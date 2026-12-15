# stateset-test-utils

Internal test fixtures, domain builders, and PostgreSQL connection helpers shared across
the [StateSet iCommerce](https://github.com/stateset/stateset-icommerce) workspace
(`publish = false`).

Provides deterministic seed factories for customers, products, orders, invoices, and
inventory, plus `postgres_url()` discovery (`POSTGRES_URL` / `DATABASE_URL`) for live
PostgreSQL parity test suites.

## Usage (Workspace Dev-Dependency)

```toml
[dev-dependencies]
stateset-test-utils = { workspace = true }
```

## License

MIT OR Apache-2.0
