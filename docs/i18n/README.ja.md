<p align="center">
  <img src="../assets/hero-banner.svg" alt="StateSet iCommerce — コマースの SQLite" width="100%" />
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="./README.zh-CN.md">简体中文</a> ·
  <b>日本語</b> ·
  <a href="./README.ko.md">한국어</a> ·
  <a href="./README.de.md">Deutsch</a> ·
  <a href="./README.es.md">Español</a> ·
  <a href="./README.pt-BR.md">Português</a> ·
  <a href="./README.fr.md">Français</a> ·
  <a href="./README.ar.md">العربية</a> ·
  <a href="./README.hi.md">हिन्दी</a> ·
  <a href="./README.id.md">Bahasa Indonesia</a>
</p>

# StateSet iCommerce v2.0 — コマースの SQLite

[![Indexed on TensorBlock MCP Index](https://mcp-index.tensorblock.co/v1/servers/github-stateset-stateset-icommerce-9fbcdda9/badge.svg)](https://www.tensorblock.co/mcp/servers/github-stateset-stateset-icommerce-9fbcdda9)

**SaaS ロックインなし・外部 CDN なし・単一 SQLite ファイルで動くオムニチャネル＆AI エージェント対応コマースエンジン。**
注文・在庫・商品・カート・決済・返金・返品・サブスクリプション・倉庫管理・複式簿記会計まで、すべてが**あなたのプロセス内とローカル DB ファイル**で完結します。

金額計算は全レイヤーで **128 ビット厳密十進演算（Rust `Decimal` / JS `BigInt`）** を使用し、浮動小数点誤差をゼロにします。

## 日本市場向け機能（`--region japan`）

- **小数点なし JPY（0 桁通貨）＆内税 10% 消費税（`pricesIncludeTax: true`）**：総額表示義務に完全対応した厳密な内税抽出（`¥1,100 → 消費税 ¥100`）を標準装備。
- **国内配送・グローバル配送プリセット**：ヤマト宅急便・速達・日本郵便 EMS の送料ゾーンをワンコマンドで設定。
- **インボイス制度（適格請求書 / T 番号）対応**：領収書・請求書への登録番号印字と改ざん検知可能な SHA-256 レシートダイジェスト。
- **多様な決済手段＆LINE 連携**：Stripe（カード・Apple/Google Pay・コンビニ決済等）、代金引換（上限設定可）、請求書払い、LINE 公式アカウント導線に対応。
- **18 言語ストアフロント＆越境 EC 対応**：日本語 UI に加え、多通貨 `BigInt` 表示換算（`JPY / USD / EUR / KRW / CNY / SGD`）や在庫復活通知（Back-in-Stock）、共有決済リンク（`/pay/:slug`）を標準搭載。
- **AI エージェント対応（MCP + OpenAPI 3.1）**：厳格カーネルポリシー（`--strict`）による安全な自律運用。

## 60 秒クイックスタート

```bash
# 1. 日本リージョン設定でストアを初期化（JPY・ja-JP・内税 10%・国内配送・厳格カーネル）
npx -y -p @stateset/cli stateset-server setup --region japan --name "京都抹茶ストア"

# 2. サーバー起動（/shop・/pos・/ ダッシュボード・/mcp が即座に稼働）
npx -y -p @stateset/cli stateset-server start --strict --apply
```

## 10 秒オフラインデモ（ビルド不要・API キー不要）

```bash
npx -y -p @stateset/cli stateset-demo
```

## アプリへの組み込み（Rust / Node.js / Python）

```bash
cargo add stateset-sdk --features full   # Rust
npm install @stateset/embedded           # Node.js
pip install stateset-embedded            # Python
```

```javascript
import { Commerce } from '@stateset/embedded';

const commerce = new Commerce('./store.db');
const customer = await commerce.customers.create({
  email: 'hana@example.jp',
  firstName: '花',
  lastName: '佐藤',
});
```

## MCP サーバー設定（Claude Desktop / Cursor / VS Code）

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

## ドキュメント

- [英語メイン README](../../README.md)
- [世界 12 リージョン対応ガイド](../src/global-commerce.md)
- [セルフホストサーバーガイド（stateset-server）](../src/icommerce-server.md)
- [変更履歴（CHANGELOG.md）](../../CHANGELOG.md)
