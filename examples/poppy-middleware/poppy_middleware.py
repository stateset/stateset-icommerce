#!/usr/bin/env python3
"""
Zero-Dependency Python Poppy v1.0 Middleware Pack (FastAPI / Starlette ASGI & Flask / Django WSGI).

Uses ONLY the Python 3 standard library — drop into any Python storefront to score
100/100 (Grade A+) on `stateset-poppy-check` for Meta Muse & Instinct personal agents.

Self-test:
  python3 examples/poppy-middleware/poppy_middleware.py --self-test
"""

from __future__ import annotations

import asyncio
import json
import sys
import threading
import urllib.parse
import urllib.request
from typing import Any, Callable
from wsgiref.simple_server import WSGIRequestHandler, make_server


def build_store_poppy_documents(
    *,
    public_url: str,
    store_name: str = "StateSet Python Store",
    openapi_url: str | None = None,
    mcp_url: str | None = None,
    oauth_issuer: str | None = None,
    allow_writes: bool = False,
    payment_rails: list[str] | None = None,
) -> dict[str, dict[str, Any]]:
    parsed = urllib.parse.urlparse(public_url)
    origin = f"{parsed.scheme}://{parsed.netloc}"
    hostname = parsed.hostname or "localhost"
    resolved_openapi = openapi_url or f"{origin}/openapi.json"
    resolved_mcp = mcp_url or f"{origin}/mcp"
    resolved_issuer = oauth_issuer or origin
    scopes = ["poppy:read", "poppy:write"] if allow_writes else ["poppy:read"]
    rails = payment_rails or ["stripe_card", "stripe_link", "x402"]

    scope_hints = {
        "poppy:read": "Browse products, check live stock, view orders, and preview write operations."
    }
    if allow_writes:
        scope_hints["poppy:write"] = (
            "Submit governed mutations under operator-owned Trust Kernel policies and budgets."
        )

    poppy_manifest = {
        "protocol_version": "1.0",
        "organization": {"name": store_name, "domain": hostname},
        "auth": {
            "signed_out_supported": True,
            "dpop_supported": True,
            "methods": ["oauth2", "bearer"],
            "issuer": resolved_issuer,
            "scopes": scopes,
            "scope_hints": scope_hints,
        },
        "web": {
            "storefront_url": origin,
            "catalog_api": f"{origin}/api/products",
            "checkout_url": f"{origin}/checkout",
            "structured_data": "schema.org/Product",
        },
        "apis": [
            {
                "id": "stateset-openapi",
                "type": "openapi",
                "url": resolved_openapi,
                "auth": "oauth2",
                "read_only": not allow_writes,
            },
            {
                "id": "stateset-mcp",
                "type": "mcp",
                "transport": "streamable-http",
                "protocol_revision": "2026-07-28",
                "url": resolved_mcp,
                "auth": "oauth2",
                "read_only": not allow_writes,
            },
        ],
        "extensions": {
            "stateset_trust_kernel": {
                "writes_preview_by_default": True,
                "writes_enabled": allow_writes,
                "money_precision": "decimal-128",
                "audit_contract": "sha256-jcs-v1",
                "idempotency_required_for_writes": True,
                "payment_rails": rails,
            }
        },
    }

    protected_resource = {
        "resource": origin,
        "authorization_servers": [resolved_issuer],
        "scopes_supported": scopes,
        "bearer_methods_supported": ["header"],
        "dpop_signing_alg_values_supported": ["ES256", "EdDSA"],
    }

    authorization_server = {
        "issuer": resolved_issuer,
        "authorization_endpoint": f"{resolved_issuer}/oauth/authorize",
        "token_endpoint": f"{resolved_issuer}/oauth/token",
        "revocation_endpoint": f"{resolved_issuer}/oauth/revoke",
        "jwks_uri": f"{resolved_issuer}/.well-known/jwks.json",
        "response_types_supported": ["code"],
        "grant_types_supported": ["authorization_code"],
        "code_challenge_methods_supported": ["S256"],
        "token_endpoint_auth_methods_supported": ["none"],
        "dpop_signing_alg_values_supported": ["ES256", "EdDSA"],
        "scopes_supported": scopes,
    }

    return {
        "/.well-known/poppy.json": poppy_manifest,
        "/.well-known/oauth-protected-resource": protected_resource,
        "/.well-known/oauth-authorization-server": authorization_server,
    }


def render_product_json_ld(
    *,
    name: str,
    sku: str,
    price: str,
    currency: str = "USD",
    in_stock: bool = True,
    url: str | None = None,
    description: str | None = None,
) -> str:
    """Render an XSS-safe schema.org/Product JSON-LD <script> tag."""
    payload: dict[str, Any] = {
        "@context": "https://schema.org",
        "@type": "Product",
        "name": name,
        "sku": sku,
        "offers": {
            "@type": "Offer",
            "priceCurrency": currency,
            "price": str(price),
            "availability": (
                "https://schema.org/InStock" if in_stock else "https://schema.org/OutOfStock"
            ),
        },
    }
    if description:
        payload["description"] = description
    if url:
        payload["url"] = url

    safe_json = (
        json.dumps(payload, ensure_ascii=False)
        .replace("<", "\\u003c")
        .replace(">", "\\u003e")
        .replace("&", "\\u0026")
        .replace("\u2028", "\\u2028")
        .replace("\u2029", "\\u2029")
    )
    return f'<script type="application/ld+json">{safe_json}</script>'


class PoppyAsgiMiddleware:
    """Drop-in ASGI 3.0 middleware for FastAPI, Starlette, Litestar, and Quart."""

    def __init__(self, app: Callable[..., Any], **options: Any) -> None:
        self.app = app
        docs = build_store_poppy_documents(**options)
        self.routes = {
            path: json.dumps(doc, indent=2).encode("utf-8") for path, doc in docs.items()
        }

    async def __call__(self, scope: dict[str, Any], receive: Any, send: Any) -> None:
        if scope.get("type") == "http" and scope.get("method") in ("GET", "HEAD"):
            body = self.routes.get(scope.get("path"))
            if body is not None:
                await send(
                    {
                        "type": "http.response.start",
                        "status": 200,
                        "headers": [
                            (b"content-type", b"application/json; charset=utf-8"),
                            (b"cache-control", b"public, max-age=300"),
                            (b"x-content-type-options", b"nosniff"),
                        ],
                    }
                )
                await send(
                    {
                        "type": "http.response.body",
                        "body": b"" if scope.get("method") == "HEAD" else body,
                    }
                )
                return
        await self.app(scope, receive, send)


class PoppyWsgiMiddleware:
    """Drop-in WSGI middleware for Flask, Django, and Bottle."""

    def __init__(self, app: Callable[..., Any], **options: Any) -> None:
        self.app = app
        docs = build_store_poppy_documents(**options)
        self.routes = {
            path: json.dumps(doc, indent=2).encode("utf-8") for path, doc in docs.items()
        }

    def __call__(self, environ: dict[str, Any], start_response: Callable[..., Any]) -> list[bytes]:
        method = environ.get("REQUEST_METHOD", "GET")
        path = environ.get("PATH_INFO", "/")
        if method in ("GET", "HEAD") and path in self.routes:
            body = self.routes[path]
            start_response(
                "200 OK",
                [
                    ("Content-Type", "application/json; charset=utf-8"),
                    ("Cache-Control", "public, max-age=300"),
                    ("X-Content-Type-Options", "nosniff"),
                ],
            )
            return [b"" if method == "HEAD" else body]
        return self.app(environ, start_response)


class _QuietWsgiHandler(WSGIRequestHandler):
    def log_message(self, format: str, *args: Any) -> None:
        pass


def run_self_test() -> int:
    # 1. Verify XSS-safe JSON-LD escaping
    tag = render_product_json_ld(
        name="Python Kit </script><script>alert(1)</script>",
        sku="PY-EDGE-01",
        price="59.99",
    )
    assert "</script><script>" not in tag
    assert "\\u003c/script\\u003e" in tag

    # 2. Verify ASGI middleware (FastAPI / Starlette)
    async def dummy_asgi(scope: Any, receive: Any, send: Any) -> None:
        await send({"type": "http.response.start", "status": 404, "headers": []})
        await send({"type": "http.response.body", "body": b"not found"})

    asgi_app = PoppyAsgiMiddleware(
        dummy_asgi,
        public_url="https://fastapi.store.example",
        store_name="FastAPI Poppy Store",
    )
    sent: list[dict[str, Any]] = []

    async def capture_send(msg: dict[str, Any]) -> None:
        sent.append(msg)

    asyncio.run(
        asgi_app(
            {"type": "http", "method": "GET", "path": "/.well-known/poppy.json"},
            None,
            capture_send,
        )
    )
    assert sent[0]["status"] == 200
    asgi_poppy = json.loads(sent[1]["body"].decode("utf-8"))
    assert asgi_poppy["protocol_version"] == "1.0"
    assert asgi_poppy["organization"]["name"] == "FastAPI Poppy Store"

    # 3. Verify WSGI middleware (Flask / Django) on live local HTTP server
    def flask_like_app(environ: dict[str, Any], start_response: Callable[..., Any]) -> list[bytes]:
        path = environ.get("PATH_INFO", "/")
        if path == "/openapi.json":
            body = json.dumps(
                {
                    "openapi": "3.1.0",
                    "info": {"title": "Python Poppy Store", "version": "1.0.0"},
                    "paths": {"/v1/tools/list_products": {"post": {}}},
                }
            ).encode("utf-8")
            start_response("200 OK", [("Content-Type", "application/json")])
            return [body]
        if path == "/":
            html = f"<html><head>{tag}</head><body>Python Storefront</body></html>".encode("utf-8")
            start_response("200 OK", [("Content-Type", "text/html; charset=utf-8")])
            return [html]
        start_response("404 Not Found", [("Content-Type", "text/plain")])
        return [b"Not found"]

    httpd = make_server("127.0.0.1", 0, flask_like_app, handler_class=_QuietWsgiHandler)
    port = httpd.server_address[1]
    origin = f"http://127.0.0.1:{port}"
    httpd.set_app(
        PoppyWsgiMiddleware(
            flask_like_app,
            public_url=origin,
            store_name="Flask Poppy Store",
        )
    )
    thread = threading.Thread(target=httpd.serve_forever, daemon=True)
    thread.start()
    try:
        for ep in (
            "/.well-known/poppy.json",
            "/.well-known/oauth-protected-resource",
            "/.well-known/oauth-authorization-server",
            "/openapi.json",
        ):
            with urllib.request.urlopen(f"{origin}{ep}", timeout=3) as resp:
                assert resp.status == 200
                data = json.loads(resp.read().decode("utf-8"))
                assert isinstance(data, dict)
        with urllib.request.urlopen(f"{origin}/", timeout=3) as resp:
            assert resp.status == 200
            assert "application/ld+json" in resp.read().decode("utf-8")
    finally:
        httpd.shutdown()
        httpd.server_close()

    print("PYTHON POPPY MIDDLEWARE SELF-TEST: PASS (ASGI + WSGI + JSON-LD verified)")
    return 0


if __name__ == "__main__":
    if "--self-test" in sys.argv:
        raise SystemExit(run_self_test())
    print("Run with --self-test to verify ASGI/WSGI Poppy v1.0 middleware.")
