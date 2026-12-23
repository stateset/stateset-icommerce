<p align="center">
  <img src="../assets/hero-banner.svg" alt="StateSet iCommerce — कॉमर्स का SQLite" width="100%" />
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
  <b>हिन्दी</b> ·
  <a href="./README.id.md">Bahasa Indonesia</a>
</p>

# StateSet iCommerce v2.0 — कॉमर्स का SQLite

[![Indexed on TensorBlock MCP Index](https://mcp-index.tensorblock.co/v1/servers/github-stateset-stateset-icommerce-9fbcdda9/badge.svg)](https://www.tensorblock.co/mcp/servers/github-stateset-stateset-icommerce-9fbcdda9)

**एक ही SQLite फ़ाइल में चलने वाला सेल्फ-होस्टेड ओमनीचैनल और AI-एजेंट कॉमर्स इंजन — ज़ीरो SaaS शुल्क, ज़ीरो बाहरी CDN, और पूर्ण डेटा संप्रभुता (DPDP-अनुकूल)।**
ऑर्डर, इन्वेंट्री, प्रोडक्ट कैटलॉग, कार्ट/चेकआउट, पेमेंट, रिफंड, रिटर्न, सब्सक्रिप्शन, वेयरहाउस और डबल-एंट्री अकाउंटिंग सब **आपके अपने सर्वर पर** 128-बिट सटीक दशमलव गणित (`Decimal` / `BigInt`) के साथ चलता है।

## भारत के लिए विशेष रूप से निर्मित (`--region india`)

- **ज़ीरो-फ़ीस नेटिव UPI QR (`upi_qr`)**: चेकआउट पर सीधे NPCI `upi://pay?...` लिंक/QR जनरेट करता है (GPay, PhonePe, Paytm, BHIM में तुरंत स्कैन)।
- **Razorpay एडॉप्टर और क्रिप्टोग्राफिक वेबहुक**: `createRazorpayPaymentLink` (सटीक `BigInt` पैसे में) और `x-razorpay-signature` HMAC-SHA256 ऑटो-रिकंसिलिएशन।
- **कैश ऑन डिलीवरी (`cod`) + अधिकतम सीमा (`codMaxAmount`)**: COD ऑर्डर पर सटीक सीमा और व्हाट्सऐप ऑर्डरिंग।
- **GST-समावेशी मूल्य और सटीक CGST + SGST / IGST विभाजन**: `pricesIncludeTax: true`, इंट्रा-स्टेट `CGST + SGST` बनाम इंटर-स्टेट `IGST` का शुद्ध `BigInt` ब्रेकडाउन, और टैक्स इनवॉइस पर **GSTIN** सपोर्ट।
- **व्हाट्सऐप कॉमर्स, `/pay/:slug` पेमेंट लिंक और ऑफलाइन POS (`/pos`)**: 2G/3G पर भी तेज़ लोड होने वाला हल्का `/shop` स्टोरफ्रंट (हिन्दी सहित 18 भाषाएँ), बैक-इन-स्टॉक अलर्ट, और Delhivery / Shiprocket / Blue Dart शिपिंग प्रीसेट।
- **AI एजेंट्स के लिए तैयार**: बिल्ट-इन MCP सर्वर (`/mcp`), OpenAPI 3.1.0, SHA-256 वेरिफ़ाइबल रसीदें और स्ट्रिक्ट कर्नल पॉलिसी (`--strict`)।

## 60 सेकंड में शुरुआत करें

```bash
# 1. इंडिया रीजन स्टोर सेटअप करें (INR, hi-IN, 18% GST सहित, पैन-इंडिया शिपिंग, स्ट्रिक्ट कर्नल)
npx -y -p @stateset/cli stateset-server setup --region india --name "जयपुर क्राफ्ट्स"

# 2. सर्वर चालू करें (/shop, /pos, डैशबोर्ड /, और MCP /mcp)
npx -y -p @stateset/cli stateset-server start --strict --apply
```

## 10-सेकंड ऑफलाइन डेमो (कोई API की आवश्यक नहीं)

```bash
npx -y -p @stateset/cli stateset-demo
```

## अपने ऐप में एम्बेड करें (Rust / Node.js / Python)

```bash
cargo add stateset-sdk --features full   # Rust
npm install @stateset/embedded           # Node.js
pip install stateset-embedded            # Python
```

```javascript
import { Commerce } from '@stateset/embedded';

const commerce = new Commerce('./store.db');
const customer = await commerce.customers.create({
  email: 'aarav@example.in',
  firstName: 'आरव',
  lastName: 'शर्मा',
});
```

## AI एजेंट्स के लिए MCP कॉन्फ़िगरेशन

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

## दस्तावेज़

- [मुख्य अंग्रेज़ी दस्तावेज़ (README.md)](../../README.md)
- [12 वैश्विक क्षेत्रों की कॉमर्स गाइड](../src/global-commerce.md)
- [सेल्फ-होस्टेड सर्वर गाइड (stateset-server)](../src/icommerce-server.md)
- [परिवर्तन लॉग (CHANGELOG.md)](../../CHANGELOG.md)
