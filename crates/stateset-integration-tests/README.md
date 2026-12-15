# stateset-integration-tests

Internal end-to-end Rust integration test suite for the
[StateSet iCommerce](https://github.com/stateset/stateset-icommerce) workspace
(`publish = false`).

Exercises cross-crate workflows spanning `stateset-embedded`, `stateset-db` (SQLite and
PostgreSQL), `stateset-core`, `stateset-policy`, `stateset-pricing`, `stateset-http`, and
`stateset-sync`.

## Running Tests

```bash
cargo test -p stateset-integration-tests
```

## License

MIT OR Apache-2.0
