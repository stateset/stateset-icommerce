<p align="center">
  <img src="../assets/hero-banner.svg" alt="StateSet iCommerce — SQLite untuk E-Commerce" width="100%" />
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="./README.zh-CN.md">简体中文</a> ·
  <a href="./README.ja.md">日本語</a> ·
  <a href="./README.ko.md">한국어</a> ·
  <a href="./README.de.md">Deutsch</a> ·
  <a href="./README.es.md">Español</a> ·
  <a href="./README.pt-BR.md">Português</a> ·
  <a href="./README.fr.md">Français</a> ·
  <a href="./README.ar.md">العربية</a> ·
  <a href="./README.hi.md">हिन्दी</a> ·
  <b>Bahasa Indonesia</b>
</p>

# StateSet iCommerce v2.0 — SQLite untuk E-Commerce

[![Indexed on TensorBlock MCP Index](https://mcp-index.tensorblock.co/v1/servers/github-stateset-stateset-icommerce-9fbcdda9/badge.svg)](https://www.tensorblock.co/mcp/servers/github-stateset-stateset-icommerce-9fbcdda9)

**Mesin e-commerce omnichannel & AI agent self-hosted dalam satu file SQLite — tanpa biaya SaaS, tanpa CDN eksternal, dan super ringan bahkan di jaringan 2G/3G.**
Pesanan, inventaris, katalog, keranjang & checkout, pembayaran, refund, retur, langganan, gudang, dan pembukuan akuntansi berjalan **langsung di server Anda sendiri** dengan perhitungan desimal presisi 128-bit (`Decimal` / `BigInt`).

## Siap Pakai untuk Indonesia & Asia Tenggara (`--region sea`)

- **Pembayaran Lokal Tanpa Biaya SaaS**: Mendukung **Bayar di Tempat (`cod` dengan batas nominal)**, **PromptPay QR** (Thailand), **PayNow QR** (Singapura), serta **Stripe** dan multi-metode di checkout `/shop`.
- **Harga Termasuk Pajak (PPN / GST / VAT)**: Preset pajak siap pakai untuk **ID 11% PPN, SG 9% GST, MY 8% SST, TH 7% VAT, PH 12% VAT, VN 10% VAT** (`pricesIncludeTax: true`) plus zona pengiriman Ninja Van / J&T Express.
- **Impor Otomatis CSV Shopee, Lazada, WooCommerce & Shopify**: Migrasikan katalog produk dari **Shopee** (`Parent SKU`, `Product Name`), **WooCommerce**, atau **Shopify** dalam satu perintah.
- **WhatsApp / LINE Commerce & Link Pembayaran `/pay/:slug`**: Tombol pesan langsung via WhatsApp/LINE, checkout berbasis nomor HP & patokan alamat, notifikasi stok kembali tersedia (_Notify Me_), dan kasir toko offline (`/pos`).
- **18 Bahasa + Multi-Mata Uang `BigInt`**: Termasuk **Bahasa Indonesia (`id`)**, **Bahasa Melayu (`ms`)**, **Thai (`th`)**, **Tiếng Việt (`vi`)**, Inggris, dan Mandarin.
- **Siap untuk Agen AI**: Server MCP (`/mcp`), OpenAPI 3.1.0, struk terverifikasi SHA-256, dan kernel kebijakan ketat (`--strict`).

## Mulai dalam 60 Detik

```bash
# 1. Setup toko Asia Tenggara / Indonesia (IDR, id-ID, PPN 11% termasuk, kurir lokal)
npx -y -p @stateset/cli stateset-server setup --region sea --locale id-ID --currency IDR --name "Kopi Nusantara"

# 2. Jalankan server (/shop, kasir /pos, Dashboard /, dan MCP /mcp)
npx -y -p @stateset/cli stateset-server start --strict --apply
```

## Demo Offline 10 Detik (Tanpa Kompilasi, Tanpa API Key)

```bash
npx -y -p @stateset/cli stateset-demo
```

## Embed di Aplikasi Anda (Rust / Node.js / Python)

```bash
cargo add stateset-sdk --features full   # Rust
npm install @stateset/embedded           # Node.js
pip install stateset-embedded            # Python
```

```javascript
import { Commerce } from '@stateset/embedded';

const commerce = new Commerce('./store.db');
const customer = await commerce.customers.create({
  email: 'budi@contoh.id',
  firstName: 'Budi',
  lastName: 'Santoso',
});
```

## Konfigurasi MCP untuk Agen AI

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

## Dokumentasi

- [Dokumentasi Utama Bahasa Inggris (README.md)](../../README.md)
- [Panduan Commerce Global (12 Wilayah)](../src/global-commerce.md)
- [Panduan Server Self-Hosted (stateset-server)](../src/icommerce-server.md)
- [Catatan Rilis (CHANGELOG.md)](../../CHANGELOG.md)
