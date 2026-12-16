<p align="center">
  <img src="../assets/hero-banner.svg" alt="StateSet iCommerce — Le SQLite du commerce" width="100%" />
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="./README.zh-CN.md">简体中文</a> ·
  <a href="./README.ja.md">日本語</a> ·
  <a href="./README.ko.md">한국어</a> ·
  <a href="./README.de.md">Deutsch</a> ·
  <a href="./README.es.md">Español</a> ·
  <a href="./README.pt-BR.md">Português</a> ·
  <b>Français</b> ·
  <a href="./README.ar.md">العربية</a> ·
  <a href="./README.hi.md">हिन्दी</a> ·
  <a href="./README.id.md">Bahasa Indonesia</a>
</p>

# StateSet iCommerce v2.0 — Le SQLite du Commerce

[![Indexed on TensorBlock MCP Index](https://mcp-index.tensorblock.co/v1/servers/github-stateset-stateset-icommerce-9fbcdda9/badge.svg)](https://www.tensorblock.co/mcp/servers/github-stateset-stateset-icommerce-9fbcdda9)

**Moteur e-commerce omnicanal et agentique auto-hébergé dans un seul fichier SQLite — souveraineté RGPD, zéro frais SaaS, zéro CDN externe.**
Commandes, stocks, catalogue, panier et paiement, remboursements, retours, abonnements, logistique et comptabilité en partie double tournent **directement dans votre processus**, avec une arithmétique décimale exacte sur 128 bits (`Decimal` / `BigInt`).

## Conçu pour l'Europe, la Suisse et l'Afrique francophone (`--region eu` / `--region africa`)

- **Souveraineté RGPD par défaut** : Zéro télémétrie cloud, zéro script tiers — toutes vos données restent dans votre base SQLite locale (ou PostgreSQL).
- **Prix TTC (TVA incluse) + Autoliquidation B2B UE** : Extraction exacte `BigInt` de la TVA (**FR 20 %, BE 21 %, CH 8,1 %, MA 20 %, DE 19 %**), **autoliquidation B2B à 0 %** automatique sur numéro de TVA intracommunautaire valide, et export **Facture électronique EN 16931 / UBL 2.1 XML** (`GET /api/commerce/orders/:id/e-invoice`).
- **Paiements locaux sans intermédiaire** : **QR SEPA EPC069-12**, paiement sur facture (`net_invoice`), paiement à la livraison (`cod` plafonné), **Stripe**, **Paystack** et **M-Pesa** (Afrique).
- **Vitrine `/shop` en 18 langues + Point de vente offline (`/pos`)** : Multi-devises `BigInt` (`EUR / CHF / USD / XOF / MAD / ZAR`), liens de paiement `/pay/:slug`, alertes de retour en stock, commande WhatsApp et import CSV **WooCommerce / Shopify**.
- **Agents IA gouvernés** : Serveur MCP (`/mcp`), OpenAPI 3.1.0, reçus infalsifiables SHA-256 et noyau de politique stricte (`--strict`).

## Démarrage en 60 secondes

```bash
# 1. Initialiser une boutique européenne (EUR, fr-FR, TVA 20 % TTC, zones UE, noyau strict)
npx -y -p @stateset/cli stateset-server setup --region eu --name "Atelier Paris"

# 2. Démarrer le serveur (/shop, caisse /pos, tableau de bord /, MCP /mcp)
npx -y -p @stateset/cli stateset-server start --strict --apply
```

## Démo hors-ligne en 10 secondes (zéro compilation, zéro clé API)

```bash
npx -y -p @stateset/cli stateset-demo
```

## Intégration dans votre application (Rust / Node.js / Python)

```bash
cargo add stateset-sdk --features full   # Rust
npm install @stateset/embedded           # Node.js
pip install stateset-embedded            # Python
```

```javascript
import { Commerce } from '@stateset/embedded';

const commerce = new Commerce('./store.db');
const customer = await commerce.customers.create({
  email: 'claire@exemple.fr',
  firstName: 'Claire',
  lastName: 'Moreau',
});
```

## Configuration MCP pour agents IA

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

## Documentation

- [Documentation principale en anglais (README.md)](../../README.md)
- [Guide Commerce Global (12 régions)](../src/global-commerce.md)
- [Guide du serveur auto-hébergé (stateset-server)](../src/icommerce-server.md)
- [Journal des modifications (CHANGELOG.md)](../../CHANGELOG.md)
