# StateSet Binding Interface Generator

Declarative interface generator for StateSet iCommerce language bindings.

Reads `spec.yaml` (with zero external YAML dependencies) and emits:
- TypeScript declarations (`commerce.generated.d.ts`)
- Python typing stubs (`commerce_generated.pyi`)
- Go typed client interfaces (`commerce_generated.go`)
- OpenAPI 3.1 JSON (`openapi.generated.json`)
- Machine-readable intermediate representation (`ir.json`)

## Usage

Generate outputs into a directory:

```bash
node bindings/generator/generate.mjs --out /tmp/stateset-generated
```

Verify generated outputs are up to date:

```bash
node bindings/generator/generate.mjs --check
```

Run the generator test suite:

```bash
node --test bindings/generator/generate.test.mjs
```

## License

MIT OR Apache-2.0
