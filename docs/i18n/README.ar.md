<p align="center">
  <img src="../assets/hero-banner.svg" alt="StateSet iCommerce — محرك التجارة المدمج" width="100%" />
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
  <b>العربية</b> ·
  <a href="./README.hi.md">हिन्दी</a> ·
  <a href="./README.id.md">Bahasa Indonesia</a>
</p>

<div dir="rtl">

# StateSet iCommerce v2.0 — «SQLite للتجارة الإلكترونية»

[![Indexed on TensorBlock MCP Index](https://mcp-index.tensorblock.co/v1/servers/github-stateset-stateset-icommerce-9fbcdda9/badge.svg)](https://www.tensorblock.co/mcp/servers/github-stateset-stateset-icommerce-9fbcdda9)

**محرك تجارة شاملة وتجارة وكلاء الذكاء الاصطناعي يعمل ذاتياً في ملف SQLite واحد — بدون رسوم SaaS، وبدون اعتماد على شبكات CDN خارجية، وبسيادة كاملة للبيانات.**
الطلبات، المخزون، المنتجات، سلة التسوق والدفع، المبالغ المستردة، المرتجعات، الاشتراكات، إدارة المستودعات والمحاسبة مزدوجة القيد تعمل جميعها **داخل خادمك الخاص** باستخدام حسابات عشرية دقيقة (`Decimal` / `BigInt`) دون أي أخطاء فاصلة عائمة.

## مصمم خصيصاً للشرق الأوسط والخليج العربي (`--region mena`)

- **واجهة متجر عربية كاملة من اليمين إلى اليسار (`RTL`)**: دعم أصيل للغة العربية ضمن 18 لغة جاهزة في `/shop`.
- **متوافق مع هيئة الزكاة والضريبة والجمارك (ZATCA) وضريبة القيمة المضافة**: أسعار شاملة للضريبة (`pricesIncludeTax: true`) لضريبة القيمة المضافة في **السعودية 15%، الإمارات 5%، البحرين 10%، عُمان 5%، ومصر 14%**، مع توليد تلقائي لرمز **ZATCA Phase 1 TLV Base64 QR** على الفواتير والإيصالات القابلة للطباعة.
- **دعم العملات ذات 3 خانات عشرية**: دقة حسابية كاملة لـ **SAR و AED و KWD و BHD و OMR و QAR و EGP** عبر `BigInt`.
- **وسائل الدفع المحلية والتجارة عبر واتساب**: دعم **الدفع عند الاستلام (`cod`)** مع حد أقصى اختياري، محول **Tap Payments** (مدى / Apple Pay / STC Pay / KNET) مع تحقق تشفيري للـ Webhooks، الطلب المباشر عبر **واتساب**، والعناوين المعتمدة على رقم الهاتف والمعالم القريبة، إضافة إلى روابط الدفع القابلة للمشاركة (`/pay/:slug`).
- **نقطة بيع للمتاجر الفعلية (`/pos`) تعمل دون اتصال** + إشعارات توفر المخزون تلقائياً + وكيل ذكاء اصطناعي عبر **MCP (`/mcp`)** و **OpenAPI 3.1.0**.

## تشغيل متجرك خلال 60 ثانية

</div>

```bash
# 1. إعداد متجر للشرق الأوسط والخليج (SAR، ar-SA RTL، ضريبة 15% شاملة، شحن Aramex/SMSA)
npx -y -p @stateset/cli stateset-server setup --region mena --name "متجر الرياض"

# 2. تشغيل الخادم (/shop و /pos ولوحة التحكم / و /mcp)
npx -y -p @stateset/cli stateset-server start --strict --apply
```

<div dir="rtl">

## عرض تجريبي محلي خلال 10 ثوانٍ (بدون مفاتيح API)

</div>

```bash
npx -y -p @stateset/cli stateset-demo
```

<div dir="rtl">

## التضمين المباشر في تطبيقك (Rust / Node.js / Python)

</div>

```bash
cargo add stateset-sdk --features full   # Rust
npm install @stateset/embedded           # Node.js
pip install stateset-embedded            # Python
```

```javascript
import { Commerce } from '@stateset/embedded';

const commerce = new Commerce('./store.db');
const customer = await commerce.customers.create({
  email: 'noura@example.sa',
  firstName: 'نورة',
  lastName: 'العتيبي',
});
```

<div dir="rtl">

## ربط وكلاء الذكاء الاصطناعي عبر MCP

</div>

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

<div dir="rtl">

## روابط التوثيق

- [التوثيق الرئيسي بالإنجليزية (README.md)](../../README.md)
- [دليل التجارة العالمية لـ 12 إقليماً](../src/global-commerce.md)
- [دليل الخادم الذاتي (stateset-server)](../src/icommerce-server.md)
- [سجل التغييرات (CHANGELOG.md)](../../CHANGELOG.md)

</div>
