# stateset-benches

Internal Criterion benchmark suite for the [StateSet iCommerce](https://github.com/stateset/stateset-icommerce)
workspace (`publish = false`).

Measures throughput and latency across embedded SQLite commerce operations, pricing
calculations, cryptographic primitives (classical + CNSA 2.0 / post-quantum), policy
evaluation, and sync outbox pipelines.

## Running Benchmarks

```bash
cargo bench -p stateset-benches
```

To run a specific benchmark target:

```bash
cargo bench -p stateset-benches --bench <bench_name>
```

## License

MIT OR Apache-2.0
