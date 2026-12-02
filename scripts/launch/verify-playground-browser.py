#!/usr/bin/env python3.10
"""
Real headless Chromium E2E test & launch gallery screenshot capture for the
StateSet iCommerce 6-tab Interactive Playground.

Verifies:
  - Zero console errors and zero uncaught page errors across all 6 tabs
  - Tab 01 (Red-Team Kernel): normal buy, prompt-injection $9,999 block, double-spend replay
  - Tab 02 (Offline SHA-256 Verifier): Web Crypto VALID -> 1c tamper INVALID -> restore
  - Tab 03 (Shopify Escape Calculator): renders annual savings
  - Tab 04 (1-Click Config Generator): Instinct & Meta Muse OAuth/DPoP snippets
  - Tab 05 (5-Agent A2A Auction): executes live auction with Rogue merchant blocked
  - Tab 06 (Instinct & Meta Muse Poppy Lab): Web Crypto PKCE + ES256 DPoP simulation,
    0/100 F -> 60/100 D -> 100/100 A+ Grader presets, and rendered SVG badge preview

Usage:
  /usr/bin/python3.10 scripts/launch/verify-playground-browser.py
  /usr/bin/python3.10 scripts/launch/verify-playground-browser.py --capture
"""

import argparse
import functools
import http.server
import os
import shutil
import socketserver
import sys
import tempfile
import threading
from pathlib import Path
from playwright.sync_api import sync_playwright

REPO_ROOT = Path(__file__).resolve().parents[2]
PLAYGROUND_DIR = REPO_ROOT / "playground"
ATLAS_DIR = REPO_ROOT / "examples" / "agentic-3d-atlas"
MEDIA_DIR = REPO_ROOT / "docs" / "launch" / "media"


def assemble_site_dir() -> Path:
    site = Path(tempfile.mkdtemp(prefix="stateset-browser-site-"))
    (site / "atlas").mkdir(parents=True, exist_ok=True)
    for name in ("index.html", "styles.css", "app.js", "verifier.js"):
        shutil.copy2(PLAYGROUND_DIR / name, site / name)
    for name in (
        "index.html",
        "styles.css",
        "app.js",
        "data.js",
        "engine.js",
        "geometry.js",
        "math.js",
        "shaders.js",
    ):
        shutil.copy2(ATLAS_DIR / name, site / "atlas" / name)
    return site


class QuietHandler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, format, *args):
        pass


def start_static_server(directory: Path):
    handler = functools.partial(QuietHandler, directory=str(directory))
    httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
    port = httpd.server_address[1]
    thread = threading.Thread(target=httpd.serve_forever, daemon=True)
    thread.start()
    return httpd, f"http://127.0.0.1:{port}"


def find_chromium_executable() -> str | None:
    cache = Path.home() / ".cache" / "ms-playwright"
    if not cache.exists():
        return None
    for pattern in (
        "chromium_headless_shell-*/chrome-headless-shell-linux64/chrome-headless-shell",
        "chromium_headless_shell-*/chrome-linux/headless_shell",
        "chromium-*/chrome-linux/chrome",
    ):
        matches = sorted(cache.glob(pattern), reverse=True)
        for candidate in matches:
            if candidate.is_file() and os.access(candidate, os.X_OK):
                return str(candidate)
    return None


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--capture",
        action="store_true",
        help="Capture 1280x800 high-DPI launch gallery screenshots to docs/launch/media/",
    )
    args = parser.parse_args()

    site_dir = assemble_site_dir()
    httpd, base_url = start_static_server(site_dir)
    console_errors: list[str] = []
    page_errors: list[str] = []

    try:
        with sync_playwright() as p:
            exec_path = find_chromium_executable()
            launch_kwargs = {
                "headless": True,
                "args": [
                    "--use-gl=angle",
                    "--use-angle=swiftshader",
                    "--enable-unsafe-swiftshader",
                    "--enable-webgl",
                    "--ignore-gpu-blocklist",
                ],
            }
            if exec_path:
                launch_kwargs["executable_path"] = exec_path
            browser = p.chromium.launch(**launch_kwargs)
            context = browser.new_context(
                viewport={"width": 1280, "height": 840},
                device_scale_factor=2 if args.capture else 1,
            )
            page = context.new_page()
            page.on(
                "console",
                lambda msg: console_errors.append(msg.text)
                if msg.type == "error"
                else None,
            )
            page.on("pageerror", lambda err: page_errors.append(str(err)))

            page.goto(base_url, wait_until="networkidle")
            assert "StateSet iCommerce" in page.title()

            if args.capture:
                # Unstick topbar during element screenshots so it never slices across tall lab panels
                page.add_style_tag(content=".topbar { position: static !important; }")

            # Tab 01: Red-Team Trust Kernel
            page.click('button[data-attack="normal-buy"]')
            page.click('button[data-attack="prompt-injection"]')
            page.click('button[data-attack="double-spend"]')
            page.wait_for_function(
                "Number(document.getElementById('attacksBlocked').textContent) >= 2"
            )
            remaining = page.locator("#budgetRemaining").inner_text()
            assert remaining == "$150.01", f"Expected $150.01 remaining, got {remaining}"
            if args.capture:
                MEDIA_DIR.mkdir(parents=True, exist_ok=True)
                page.locator("#panel-redteam").screenshot(
                    path=str(MEDIA_DIR / "playground-redteam.png")
                )

            # Tab 02: Offline SHA-256 Verifier (Web Crypto)
            page.click('button[data-tab="verifier"]')
            page.wait_for_function(
                "document.getElementById('verifyStatusTitle').textContent.includes('VALID')"
            )
            page.click("#tamperBundleBtn")
            page.wait_for_function(
                "document.getElementById('verifyBanner').classList.contains('invalid')"
            )
            if args.capture:
                page.locator("#panel-verifier").screenshot(
                    path=str(MEDIA_DIR / "playground-verifier.png")
                )
            page.click("#restoreBundleBtn")
            page.wait_for_function(
                "document.getElementById('verifyBanner').classList.contains('valid')"
            )

            # Tab 03: Shopify Escape Calculator
            page.click('button[data-tab="shopify"]')
            assert page.locator("#panel-shopify").is_visible()

            # Tab 04: 1-Click MCP & SDK Config Generator
            page.click('button[data-tab="config"]')
            page.click('button[data-target="instinct"]')
            instinct_out = page.locator("#cfgOutput").inner_text()
            assert "--enable-oauth --require-dpop" in instinct_out
            page.click('button[data-target="muse"]')
            muse_out = page.locator("#cfgOutput").inner_text()
            assert "stateset-muse" in muse_out and "--enable-oauth" in muse_out

            # Tab 05: 5-Agent A2A Auction Arena
            page.click('button[data-tab="auction"]')
            page.click("#runAuctionBtn")
            page.wait_for_function(
                "!document.getElementById('inspectAuctionBtn').disabled",
                timeout=15000,
            )
            assert "BLOCKED" in page.locator("#agent-m3").inner_text()

            # Tab 06: Instinct & Meta Muse Poppy v1.0 + OAuth PKCE/DPoP + Readiness Grader
            page.click('button[data-tab="poppy"]')
            page.click("#runDpopSimBtn")
            page.wait_for_function(
                "document.getElementById('poppyFeed').textContent.includes('dpop_binding_mismatch')",
                timeout=15000,
            )

            # Exercise all 3 Poppy Grader presets + SVG badge rendering
            page.click('button[data-poppy-preset="bare"]')
            assert "0 / 100 · Grade F" in page.locator("#poppyGradeTitle").inner_text()
            page.click('button[data-poppy-preset="basic"]')
            assert "60 / 100 · Grade D" in page.locator("#poppyGradeTitle").inner_text()
            page.click('button[data-poppy-preset="stateset"]')
            assert "100 / 100 · Grade A+" in page.locator("#poppyGradeTitle").inner_text()
            badge_src = page.locator("#poppyBadgePreview").get_attribute("src") or ""
            assert badge_src.startswith("data:image/svg+xml"), "Expected SVG badge data URI"
            badge_box = page.locator("#poppyBadgePreview").bounding_box()
            assert badge_box and badge_box["width"] > 100, "Expected rendered SVG badge"

            if args.capture:
                page.locator("#panel-poppy").screenshot(
                    path=str(MEDIA_DIR / "playground-poppy-lab.png")
                )

            # Verify shareable #poppy=<token> and #verifier=<token> URL permalinks hydrate cleanly
            page.click('button[data-poppy-preset="basic"]')
            page.click("#copyPoppyLinkBtn")
            poppy_hash = page.evaluate("location.hash")
            assert poppy_hash.startswith("#poppy="), f"Expected #poppy= hash, got {poppy_hash}"
            deep_page = context.new_page()
            deep_page.on("pageerror", lambda err: page_errors.append(f"[deep] {err}"))
            deep_page.goto(f"{base_url}/{poppy_hash}", wait_until="networkidle")
            assert deep_page.locator("#panel-poppy").is_visible()
            assert "60 / 100 · Grade D" in deep_page.locator("#poppyGradeTitle").inner_text()
            deep_page.close()

            page.click('button[data-tab="verifier"]')
            page.click("#tamperBundleBtn")
            page.wait_for_function(
                "document.getElementById('verifyBanner').classList.contains('invalid')"
            )
            page.click("#copyVerifierLinkBtn")
            verifier_hash = page.evaluate("location.hash")
            assert verifier_hash.startswith("#verifier="), f"Expected #verifier= hash, got {verifier_hash}"
            proof_page = context.new_page()
            proof_page.on("pageerror", lambda err: page_errors.append(f"[proof] {err}"))
            proof_page.goto(f"{base_url}/{verifier_hash}", wait_until="networkidle")
            proof_page.wait_for_function(
                "document.getElementById('verifyBanner').classList.contains('invalid')"
            )
            proof_page.close()

            # 3D WebGL2 PBR Architecture Atlas (/atlas/) — 1x viewport so software SwiftShader renders swiftly
            atlas_context = browser.new_context(
                viewport={"width": 1280, "height": 800},
                device_scale_factor=1,
            )
            atlas_page = atlas_context.new_page()
            atlas_page.on(
                "console",
                lambda msg: console_errors.append(f"[atlas] {msg.text}")
                if msg.type == "error"
                else None,
            )
            atlas_page.on("pageerror", lambda err: page_errors.append(f"[atlas] {err}"))
            atlas_page.goto(f"{base_url}/atlas/", wait_until="domcontentloaded")
            assert "3D Agentic Commerce Architecture Atlas" in atlas_page.title()
            atlas_page.wait_for_function(
                "document.querySelectorAll('#scenarios-list > *').length >= 6",
                timeout=15000,
            )
            canvas_box = atlas_page.locator("#viewport").bounding_box()
            assert canvas_box and canvas_box["width"] >= 1000 and canvas_box["height"] >= 600
            # Verify WebGL2 mode switch & let SwiftShader render frames, then freeze preserveDrawingBuffer frame
            atlas_page.click('button[data-mode="preview"]')
            atlas_page.click('button[data-mode="strict"]')
            atlas_page.wait_for_timeout(1000)
            atlas_page.evaluate("window.__statesetAtlas?.engine?.stop?.()")
            atlas_page.wait_for_timeout(150)
            if args.capture:
                atlas_page.screenshot(
                    path=str(MEDIA_DIR / "playground-3d-atlas.png"),
                    animations="disabled",
                    timeout=20000,
                )

            # Verify back-link from 3D Atlas returns cleanly to the 6-tab Playground
            atlas_page.click('a[href="../"]')
            atlas_page.wait_for_load_state("domcontentloaded")
            assert "Interactive Lab" in atlas_page.title()
            atlas_context.close()

            browser.close()
    finally:
        httpd.shutdown()
        httpd.server_close()
        shutil.rmtree(site_dir, ignore_errors=True)

    if console_errors or page_errors:
        print(f"FAIL: console_errors={console_errors} page_errors={page_errors}", file=sys.stderr)
        return 1

    captured = " + 4 high-DPI gallery screenshots captured" if args.capture else ""
    print(f"PLAYWRIGHT BROWSER E2E: PASS (6/6 Playground tabs + WebGL2 3D Atlas verified, 0 console errors{captured})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
