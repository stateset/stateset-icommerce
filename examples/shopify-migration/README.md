# 5-Minute Shopify → StateSet iCommerce Migration Golden Path

Migrate a real Shopify CSV export (`customers_export.csv`, `products_export.csv`,
`orders_export.csv`) into a local-first SQLite store, verify idempotency and exact
stock reconciliation, place a governed checkout against the migrated catalog, and
verify the offline tamper-evident audit bundle — all with zero external services
and zero API keys.

## Quick Run (Self-Test)

From the repository root:

```bash
npm run test:shopify-migration
```

Or run the CLI steps yourself against the sample export in
`cli/test/fixtures/shopify-golden-path/`:

```bash
# 1. Rehearse in memory (nothing written to disk)
npx -y -p @stateset/cli stateset-migrate shopify \
  --from ./cli/test/fixtures/shopify-golden-path \
  --db ./store.db

# 2. Apply to SQLite (creates store.db + ID map + archived historical orders JSONL)
npx -y -p @stateset/cli stateset-migrate shopify \
  --from ./cli/test/fixtures/shopify-golden-path \
  --db ./store.db \
  --apply

# 3. Boot local MCP HTTP + Studio against the migrated store (governed mode)
npx -y -p @stateset/cli stateset-dev \
  --db ./store.db \
  --no-seed \
  --apply \
  --kernel-policy ./kernel/examples/strict-policy.json \
  --kernel-principal ./kernel/examples/strict-principal.json \
  --kernel-store-id store:production
```

## What the Self-Test Proves

1. **Real-world Shopify CSV fidelity**: UTF-8 BOM headers, multiline quoted HTML
   in `Body (HTML)`, image-only gallery continuation rows (no phantom `$0` variants),
   multi-option variant titles (`Size / Color`), and exact decimal prices.
2. **Dry-run safety**: Preview-by-default leaves disk untouched until `--apply`.
3. **Idempotency**: Re-running with `--apply` skips all already-mapped records
   with zero duplicates.
4. **Stock & order reconciliation**: Open and partially fulfilled orders are
   migrated with exact available inventory parity; fulfilled/cancelled history is
   archived to JSONL instead of replayed as new sales.
5. **Active-only storefront catalog**: Draft products remain preserved in the
   store while excluded from public storefront queries.
6. **Governed checkout + offline audit verification**: A post-migration checkout
   runs through operator-owned kernel policy and verifies offline via
   `KernelAudit.verifyBundle(...)`.
