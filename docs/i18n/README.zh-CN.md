<p align="center">
  <img src="../assets/hero-banner.svg" alt="StateSet iCommerce — 商业领域的 SQLite" width="100%" />
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <b>简体中文</b> ·
  <a href="./README.ja.md">日本語</a> ·
  <a href="./README.ko.md">한국어</a> ·
  <a href="./README.de.md">Deutsch</a> ·
  <a href="./README.es.md">Español</a> ·
  <a href="./README.pt-BR.md">Português</a> ·
  <a href="./README.fr.md">Français</a> ·
  <a href="./README.ar.md">العربية</a> ·
  <a href="./README.hi.md">हिन्दी</a> ·
  <a href="./README.id.md">Bahasa Indonesia</a>
</p>

# StateSet iCommerce v2.0 — 商业领域的 SQLite

[![Indexed on TensorBlock MCP Index](https://mcp-index.tensorblock.co/v1/servers/github-stateset-stateset-icommerce-9fbcdda9/badge.svg)](https://www.tensorblock.co/mcp/servers/github-stateset-stateset-icommerce-9fbcdda9)

**零 SaaS 绑定、零外部 CDN、单文件 SQLite 的全渠道与 AI Agent 电商引擎。**
订单、库存、商品目录、购物车与结账、支付与退款、退货、订阅、仓库管理与复式财务核算全部运行在**你自己的进程与本地数据库文件**中——无需云端控制面、无需 API Key、无调用限流。

所有金额全链路采用 **128 位精确十进制（Rust `Decimal` / JS `BigInt`）**，永不使用浮点数。

## 为什么特别适合中国内地、香港与台湾开发者及出海品牌？

- **零境外 CDN 与字体依赖**：`/shop` 独立站、`/pos` 门店收银台、`/` 运营控制台与 `/api/storefront/docs` 全部纯本地渲染，国内网络直连秒开，无境外脚本阻塞。
- **数据主权与 PIPL 合规**：全部客户、订单与交易账本保存在自有服务器或本地 SQLite（也支持 PostgreSQL），零跨国 SaaS 遥测。
- **开箱即用的中国与大中华区预设（`--region china`）**：一键配置 `CNY`、`zh-CN`、**含税价 13% 增值税（VAT）**、香港 0% 免税 / 台湾 5% 营业税、顺丰标快/特快运费模板。
- **支持 18 种语言（含简体中文与繁体中文 `zh-tw`）**及多币种 `BigInt` 汇率切换（`CNY / HKD / TWD / USD / EUR / JPY`），天然适合跨境独立站与 DTC 出海。
- **AI Agent 原生接入**：内置 MCP Streamable HTTP（`/mcp`）、OpenAPI 3.1.0、严格策略内核（`--strict`）及离线可验证 SHA-256 交易收据，无缝对接 Claude、Cursor、DeepSeek、通义千问等智能体框架。

## 60 秒本地启动

```bash
# 1. 一键初始化中国区自托管商店（含严格策略内核、CNY、13% 含税 VAT 与运费模板）
npx -y -p @stateset/cli stateset-server setup --region china --name "我的商店"

# 2. 启动服务器（同时提供 /shop 商店、/pos 收银台、/ 控制台 与 /mcp）
npx -y -p @stateset/cli stateset-server start --strict --apply
```

> **国内网络加速提示**：如需加速 npm 安装，可临时设置 `npm_config_registry=https://registry.npmmirror.com`。

## 10 秒终端离线自证（零编译、零网络）

```bash
npx -y -p @stateset/cli stateset-demo
```

## 在应用中嵌入（Rust / Node.js / Python）

```bash
cargo add stateset-sdk --features full   # Rust 原生引擎
npm install @stateset/embedded           # Node.js 预编译二进制
pip install stateset-embedded            # Python 预编译 Wheel
```

```javascript
import { Commerce } from '@stateset/embedded';

const commerce = new Commerce('./store.db'); // 或 ':memory:'
const customer = await commerce.customers.create({
  email: 'buyer@example.cn',
  firstName: '明',
  lastName: '李',
});
```

## 面向 AI Agent 的 MCP 接入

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

## 更多文档

- [英文完整文档（README.md）](../../README.md)
- [12 大全球区域部署指南（Global Commerce Guide）](../src/global-commerce.md)
- [自托管服务器文档（stateset-server）](../src/icommerce-server.md)
- [更新日志（CHANGELOG.md）](../../CHANGELOG.md)
