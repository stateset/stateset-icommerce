# stateset-icp-iut

[![crates.io](https://img.shields.io/crates/v/stateset-icp-iut.svg)](https://crates.io/crates/stateset-icp-iut)
[![docs.rs](https://docs.rs/stateset-icp-iut/badge.svg)](https://docs.rs/stateset-icp-iut)

Rust **Implementation-Under-Test (IUT)** conformance adapter for the Intelligent Commerce
Protocol (ICP-1.0).

Reads JSON conformance test vectors on `stdin`, executes the canonical Rust ICP path
through [`stateset-crypto`](https://crates.io/crates/stateset-crypto) with
`serde_json/float_roundtrip` enabled for IEEE-754 cross-language parity, and writes JSON
outputs on `stdout`.

## Usage

```bash
cargo run -p stateset-icp-iut < vector.json
```

Used by the cross-language ICP differential conformance runner to verify byte-identical
canonicalization and signature outputs across Rust, JavaScript, Python, and Go.

## Part of StateSet iCommerce

Part of the [StateSet iCommerce](https://github.com/stateset/stateset-icommerce) engine.

## License

MIT OR Apache-2.0
