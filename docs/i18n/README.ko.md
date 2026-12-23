<p align="center">
  <img src="../assets/hero-banner.svg" alt="StateSet iCommerce — 커머스의 SQLite" width="100%" />
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="./README.zh-CN.md">简体中文</a> ·
  <a href="./README.ja.md">日本語</a> ·
  <b>한국어</b> ·
  <a href="./README.de.md">Deutsch</a> ·
  <a href="./README.es.md">Español</a> ·
  <a href="./README.pt-BR.md">Português</a> ·
  <a href="./README.fr.md">Français</a> ·
  <a href="./README.ar.md">العربية</a> ·
  <a href="./README.hi.md">हिन्दी</a> ·
  <a href="./README.id.md">Bahasa Indonesia</a>
</p>

# StateSet iCommerce v2.0 — 커머스의 SQLite

[![Indexed on TensorBlock MCP Index](https://mcp-index.tensorblock.co/v1/servers/github-stateset-stateset-icommerce-9fbcdda9/badge.svg)](https://www.tensorblock.co/mcp/servers/github-stateset-stateset-icommerce-9fbcdda9)

**SaaS 종속 없음 · 외부 CDN 없음 · 단일 SQLite 파일 기반 옴니채널 및 AI 에이전트 커머스 엔진.**
주문, 재고, 상품, 장바구니/결제, 환불, 반품, 구독, 창고 관리 및 복식부기 재무까지 모든 기능이 **내 프로세스와 로컬 데이터베이스 파일 하나**에서 동작합니다.

모든 금액은 **128비트 정밀 10진수(Rust `Decimal` / JS `BigInt`)**로 계산되어 부동소수점 오차가 없습니다.

## 한국 커머스 환경 최적화 (`--region korea`)

- **소수점 없는 KRW(0자리 통화) & 부가세 10% 포함 가격 (`pricesIncludeTax: true`)**: 표시 가격 기준 정확한 10% VAT 추출과 SHA-256 위변조 검증 영수증을 기본 지원합니다.
- **토스페이먼츠(Toss Payments) 어댑터 & 웹훅 서명 검증**: KRW 결제 승인(`confirmTossPayment`) 및 `tosspayments-webhook-signature` 검증을 내장했습니다.
- **카페24(Cafe24) CSV 자동 마이그레이션**: `상품명`, `자체 상품코드`, `판매가`, `재고수량`, `상품분류` 컬럼을 자동 감지해 즉시 SQLite 카탈로그로 이전합니다.
- **한국 배송 프리셋**: CJ대한통운 기본 택배, 익일특급, 우체국 EMS 해외배송 존을 한 번에 구성합니다.
- **18개 언어 스토어프론트 + 글로벌 역직구(D2C)**: 한국어 기본 UI, 다중 통화 `BigInt` 환율 표시(`KRW / USD / JPY / EUR`), 재입고 알림, `/pay/:slug` 공유 결제 링크를 기본 제공합니다.
- **AI 에이전트 네이티브 (MCP + OpenAPI 3.1)**: 엄격한 커널 정책(`--strict`)과 예산 한도로 안전한 자동화 운영을 지원합니다.

## 60초 빠른 시작

```bash
# 1. 한국 리전 스토어 초기화 (KRW, ko-KR, 부가세 10% 포함, 국내 배송, 엄격 커널)
npx -y -p @stateset/cli stateset-server setup --region korea --name "서울 커피 로스터스"

# 2. 서버 시작 (/shop, /pos, / 대시보드, /mcp 동시 제공)
npx -y -p @stateset/cli stateset-server start --strict --apply
```

## 10초 오프라인 데모 (컴파일 없음 · API 키 불필요)

```bash
npx -y -p @stateset/cli stateset-demo
```

## 앱에 임베드하기 (Rust / Node.js / Python)

```bash
cargo add stateset-sdk --features full   # Rust
npm install @stateset/embedded           # Node.js
pip install stateset-embedded            # Python
```

```javascript
import { Commerce } from '@stateset/embedded';

const commerce = new Commerce('./store.db');
const customer = await commerce.customers.create({
  email: 'minsu@example.kr',
  firstName: '민수',
  lastName: '김',
});
```

## AI 에이전트용 MCP 설정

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

## 문서 바로가기

- [영문 메인 README](../../README.md)
- [12개 글로벌 리전 커머스 가이드](../src/global-commerce.md)
- [셀프호스팅 서버 가이드 (stateset-server)](../src/icommerce-server.md)
- [릴리스 노트 (CHANGELOG.md)](../../CHANGELOG.md)
