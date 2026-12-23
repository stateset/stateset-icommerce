<p align="center">
  <img src="../assets/hero-banner.svg" alt="StateSet iCommerce — O SQLite do e-commerce" width="100%" />
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="./README.zh-CN.md">简体中文</a> ·
  <a href="./README.ja.md">日本語</a> ·
  <a href="./README.ko.md">한국어</a> ·
  <a href="./README.de.md">Deutsch</a> ·
  <a href="./README.es.md">Español</a> ·
  <b>Português</b> ·
  <a href="./README.fr.md">Français</a> ·
  <a href="./README.ar.md">العربية</a> ·
  <a href="./README.hi.md">हिन्दी</a> ·
  <a href="./README.id.md">Bahasa Indonesia</a>
</p>

# StateSet iCommerce v2.0 — O SQLite do E-Commerce

[![Indexed on TensorBlock MCP Index](https://mcp-index.tensorblock.co/v1/servers/github-stateset-stateset-icommerce-9fbcdda9/badge.svg)](https://www.tensorblock.co/mcp/servers/github-stateset-stateset-icommerce-9fbcdda9)

**Motor de e-commerce omnichannel e para agentes de IA em um único arquivo SQLite — zero taxa SaaS, zero CDN externo, 100 % em conformidade com a LGPD.**
Pedidos, estoque, catálogo, carrinho e checkout, pagamentos, reembolsos, devoluções, assinaturas, estoque físico e contabilidade de partidas dobradas rodando **dentro do seu próprio servidor**, com matemática decimal exata de 128 bits (`Decimal` / `BigInt`).

## Pronto para o Brasil e América do Sul (`--region latam`)

- **Pix nativo sem intermediário (0 % de taxa)**: Gera **BR Code EMVCo** válido do Banco Central (com CRC-16/CCITT-FALSE) direto no checkout e no recibo.
- **Mercado Pago integrado**: Criação de preferências Checkout Pro e reconciliação de webhooks assinados (`x-signature` HMAC-SHA256) direto no SQLite.
- **Venda pelo WhatsApp e links `/pay/:slug`**: Botão de pedido via WhatsApp (`wa.me`), links de pagamento compartilháveis para Instagram/WhatsApp, alertas de volta ao estoque (_Avise-me_) e PDV físico offline (`/pos`).
- **Impostos inclusos + CPF/CNPJ + Frete**: Preços em `BRL` com ICMS/IVA inclusos (`pricesIncludeTax: true`), campo de CPF/CNPJ no checkout e zonas de entrega Correios PAC / SEDEX.
- **Importação direta da Nuvemshop, WooCommerce e Shopify**: Detecta automaticamente CSVs da **Nuvemshop** (incluindo preços como `R$ 1.299,90`), **WooCommerce** e **Shopify**.
- **Pronto para Agentes de IA**: Servidor MCP (`/mcp`), OpenAPI 3.1.0, recibos verificáveis com SHA-256 e kernel estrito (`--strict`).

## Comece em 60 segundos

```bash
# 1. Inicialize sua loja brasileira (BRL, pt-BR, impostos inclusos, Correios, Strict Kernel)
npx -y -p @stateset/cli stateset-server setup --region latam --name "Café Mineiro"

# 2. Suba o servidor (/shop, PDV /pos, Dashboard /, MCP /mcp)
npx -y -p @stateset/cli stateset-server start --strict --apply
```

## Demonstração offline em 10 segundos (sem compilar, sem API key)

```bash
npx -y -p @stateset/cli stateset-demo
```

## Embutido na sua aplicação (Rust / Node.js / Python)

```bash
cargo add stateset-sdk --features full   # Rust
npm install @stateset/embedded           # Node.js
pip install stateset-embedded            # Python
```

```javascript
import { Commerce } from '@stateset/embedded';

const commerce = new Commerce('./store.db');
const customer = await commerce.customers.create({
  email: 'ana@exemplo.com.br',
  firstName: 'Ana',
  lastName: 'Silva',
});
```

## Integração MCP para Agentes de IA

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

## Documentação

- [Documentação principal em inglês (README.md)](../../README.md)
- [Guia Global de 12 Regiões](../src/global-commerce.md)
- [Documentação do Servidor Self-Hosted (stateset-server)](../src/icommerce-server.md)
- [Histórico de versões (CHANGELOG.md)](../../CHANGELOG.md)
