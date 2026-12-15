# Installing StateSet iCommerce MCP Server

StateSet iCommerce ("The SQLite of Commerce") runs **locally against a single SQLite file** with **zero API keys, zero accounts, and zero rate limits**, exposing 1,009 commerce, ERP, inventory, payment, and finance tools (or a focused 210-tool `core` profile).

## Option 1: Local stdio MCP (Recommended — Works Offline)

Requires Node.js >= 20.20.0. No API keys or `.env` configuration needed.

Add the following entry to your MCP client configuration (`cline_mcp_settings.json`, `claude_desktop_config.json`, or `.cursor/mcp.json`):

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

Notes for agents configuring this server:
- `--db ./store.db` automatically creates a fresh local SQLite database if it does not exist.
- Writes are **preview-only by default**; add `"--apply"` to `args` only when the user explicitly authorizes write mutations.
- `--profile` accepts `core` (210 tools), `finance`, `operations`, `agents`, or `all` (1,009 tools).

## Option 2: Zero-Install Remote Streamable HTTP MCP (Live Public Sandbox)

Connect directly with no local Node install or credentials:

```json
{
  "mcpServers": {
    "stateset-icommerce-network": {
      "url": "https://simulation.stateset.com/api/network/mcp"
    }
  }
}
```

## Verification

After adding the server, call `list_products` or `get_sales_summary` (local stdio) or `network_list_offers` (remote Streamable HTTP) to confirm tool execution succeeds.
