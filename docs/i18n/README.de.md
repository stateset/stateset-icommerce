<p align="center">
  <img src="../assets/hero-banner.svg" alt="StateSet iCommerce — Das SQLite für E-Commerce" width="100%" />
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="./README.zh-CN.md">简体中文</a> ·
  <a href="./README.ja.md">日本語</a> ·
  <a href="./README.ko.md">한국어</a> ·
  <b>Deutsch</b> ·
  <a href="./README.es.md">Español</a> ·
  <a href="./README.pt-BR.md">Português</a> ·
  <a href="./README.fr.md">Français</a> ·
  <a href="./README.ar.md">العربية</a> ·
  <a href="./README.hi.md">हिन्दी</a> ·
  <a href="./README.id.md">Bahasa Indonesia</a>
</p>

# StateSet iCommerce v2.0 — Das SQLite für E-Commerce

[![Indexed on TensorBlock MCP Index](https://mcp-index.tensorblock.co/v1/servers/github-stateset-stateset-icommerce-9fbcdda9/badge.svg)](https://www.tensorblock.co/mcp/servers/github-stateset-stateset-icommerce-9fbcdda9)

**Vollständige Omnichannel- & KI-Agenten-Commerce-Engine in einer einzigen SQLite-Datei — DSGVO-konform, ohne SaaS-Lock-in, ohne externe CDNs.**
Bestellungen, Lagerbestand, Katalog, Warenkorb/Checkout, Zahlungen, Retouren, Abonnements, Lagerlogistik und doppelte Buchführung laufen **direkt in Ihrem eigenen Prozess** — mit exakter 128-Bit-Dezimalarithmetik (`Decimal` / `BigInt`) statt Gleitkommazahlen.

## Entwickelt für den DACH-Raum (Deutschland, Österreich, Schweiz)

- **100 % DSGVO-Datensouveränität ab Werk**: Keine externen Google Fonts, kein Tracking, keine US-Cloud-Kontrollebene — alle Kundendaten bleiben in Ihrer eigenen SQLite- oder PostgreSQL-Datenbank.
- **Bruttopreise inkl. MwSt. (`pricesIncludeTax: true`)**: Exakte `BigInt`-Steuerberechnung für **DE 19 % MwSt.**, **AT 20 % USt.** und **CH 8,1 % MwSt.** sowie automatisches **EU-B2B-Reverse-Charge (0 % USt.)** bei gültiger USt-IdNr.
- **E-Rechnung (EN 16931 / UBL 2.1 / XRechnung 3.0)**: Authentifizierter XML-Export (`GET /api/commerce/orders/:id/e-invoice`) direkt aus dem Operator-Dashboard.
- **DACH-Zahlungsarten ohne SaaS-Gebühren**: **Kauf auf Rechnung (`net_invoice`)** mit Zahlungsziel, **SEPA GiroCode QR (`EPC069-12`)**, Nachnahme (`cod`), Stripe Checkout/Terminal und Geschenkkarten.
- **Rechtssicherheit & Migration**: Konfigurierbare **Impressum / AGB / Datenschutz**-Links im `/shop`-Footer, fälschungssichere SHA-256-Belege sowie automatischer CSV-Import aus **WooCommerce** (inkl. deutscher Komma-Preise wie `19,99`) und **Shopify**.
- **KI-Agenten mit Strict Kernel**: Integrierter MCP-Server (`/mcp`), OpenAPI 3.1.0, Ausgabenlimits und Offline-Audit-Verifikation.

## In 60 Sekunden startklar (`--region dach`)

```bash
# 1. DACH-Store einrichten (EUR, de-DE, 19 % MwSt. inkl., DHL Paket, Strict Kernel)
npx -y -p @stateset/cli stateset-server setup --region dach --name "Berliner Kaffeerösterei"

# 2. Server starten (/shop, Offline-POS /pos, Dashboard /, MCP /mcp)
npx -y -p @stateset/cli stateset-server start --strict --apply
```

## 10-Sekunden-Offline-Demo (ohne Build, ohne API-Keys)

```bash
npx -y -p @stateset/cli stateset-demo
```

## Direkt in Ihre Anwendung einbetten (Rust / Node.js / Python)

```bash
cargo add stateset-sdk --features full   # Rust
npm install @stateset/embedded           # Node.js
pip install stateset-embedded            # Python
```

```javascript
import { Commerce } from '@stateset/embedded';

const commerce = new Commerce('./store.db');
const customer = await commerce.customers.create({
  email: 'lukas@example.de',
  firstName: 'Lukas',
  lastName: 'Weber',
});
```

## MCP-Einrichtung für KI-Agenten (Claude / Cursor / VS Code)

```json
{
  "mcpServers": {
    "stateset-commerce": {
      "command": "npx",
      "args": [
        "-y",
        "-p",
        "@stateset/cli",
        "stateset-mcp",
        "--db",
        "./store.db",
        "--profile",
        "core"
      ]
    }
  }
}
```

## Weiterführende Dokumentation

- [Englische Hauptdokumentation (README.md)](../../README.md)
- [Globaler 12-Regionen-Leitfaden](../src/global-commerce.md)
- [Self-Hosted Server Dokumentation (stateset-server)](../src/icommerce-server.md)
- [Änderungsprotokoll (CHANGELOG.md)](../../CHANGELOG.md)
