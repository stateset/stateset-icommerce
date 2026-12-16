<p align="center">
  <img src="../assets/hero-banner.svg" alt="StateSet iCommerce — El SQLite del comercio" width="100%" />
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="./README.zh-CN.md">简体中文</a> ·
  <a href="./README.ja.md">日本語</a> ·
  <a href="./README.ko.md">한국어</a> ·
  <a href="./README.de.md">Deutsch</a> ·
  <b>Español</b> ·
  <a href="./README.pt-BR.md">Português</a> ·
  <a href="./README.fr.md">Français</a> ·
  <a href="./README.ar.md">العربية</a> ·
  <a href="./README.hi.md">हिन्दी</a> ·
  <a href="./README.id.md">Bahasa Indonesia</a>
</p>

# StateSet iCommerce v2.0 — El SQLite del Comercio

[![Indexed on TensorBlock MCP Index](https://mcp-index.tensorblock.co/v1/servers/github-stateset-stateset-icommerce-9fbcdda9/badge.svg)](https://www.tensorblock.co/mcp/servers/github-stateset-stateset-icommerce-9fbcdda9)

**Motor de comercio omnicanal y para agentes de IA, autohospedado en un solo archivo SQLite, sin comisiones SaaS ni dependencias externas.**
Pedidos, inventario, catálogo, carrito y checkout, pagos, devoluciones, suscripciones, almacén y contabilidad de doble partida ejecutándose **dentro de tu propio proceso** con aritmética decimal exacta de 128 bits (`Decimal` / `BigInt`).

## Listo para Latinoamérica y España (`--region latam` / `--region eu`)

- **Pagos locales reales**: Integración nativa con **Mercado Pago** (Checkout Pro + webhooks firmados), **Pix QR** (Brasil), **SEPA GiroCode QR** (España/UE), **Pago contra entrega (`cod`)** con límite exacto y **Stripe**.
- **Precios con IVA incluido (`pricesIncludeTax: true`)**: Tablas preconfiguradas para **MX 16 %, CO 19 %, CL 19 %, AR 21 %, PE 18 %, BR ICMS/IVA y ES 21 % IVA**, más campo de identificación fiscal (**RFC / RUT / NIF / CPF / CNPJ**) y facturas electrónicas **UBL 2.1 XML**.
- **Comercio por WhatsApp y enlaces `/pay/:slug`**: Botón de pedido directo por WhatsApp, links de pago compartibles para redes sociales, alertas de reposición (Back-in-Stock) y POS físico offline (`/pos`).
- **Migración automática desde CSV**: Importa catálogos de **Tiendanube / Nuvemshop**, **WooCommerce** (incluyendo precios con coma decimal) y **Shopify** en un comando.
- **18 idiomas + Multi-moneda FX exacto**: Tienda `/shop` en español, portugués, inglés y 15 idiomas más, con conversor multi-divisa `BigInt`.
- **Nativo para Agentes de IA**: MCP (`/mcp`), OpenAPI 3.1.0, recibos verificables con SHA-256 y kernel estricto (`--strict`).

## Inicio rápido en 60 segundos

```bash
# 1. Configurar tienda para Latinoamérica (o --region eu para España/UE)
npx -y -p @stateset/cli stateset-server setup --region latam --locale es-ES --currency MXN --name "Mi Tienda"

# 2. Iniciar servidor (/shop, POS /pos, Dashboard /, MCP /mcp)
npx -y -p @stateset/cli stateset-server start --strict --apply
```

## Demo offline de 10 segundos (sin compilar, sin API keys)

```bash
npx -y -p @stateset/cli stateset-demo
```

## Embeber en tu aplicación (Rust / Node.js / Python)

```bash
cargo add stateset-sdk --features full   # Rust
npm install @stateset/embedded           # Node.js
pip install stateset-embedded            # Python
```

```javascript
import { Commerce } from '@stateset/embedded';

const commerce = new Commerce('./store.db');
const customer = await commerce.customers.create({
  email: 'sofia@ejemplo.mx',
  firstName: 'Sofía',
  lastName: 'Ramírez',
});
```

## Configuración MCP para agentes de IA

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

## Documentación

- [Documentación principal en inglés (README.md)](../../README.md)
- [Guía de Comercio Global (12 regiones)](../src/global-commerce.md)
- [Guía del Servidor Autohospedado (stateset-server)](../src/icommerce-server.md)
- [Historial de cambios (CHANGELOG.md)](../../CHANGELOG.md)
