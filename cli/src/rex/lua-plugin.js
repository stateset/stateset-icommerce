/**
 * Superlogical Rex Lua module, multi-block layout builder, and event-watcher
 * generators for StateSet iCommerce.
 *
 * Targets Rex 1.0.1+ Lua 5.1 runtime APIs:
 *   - `rex.action`, `rex.bind`, `rex.set`, `rex.match.*`
 *   - `rex.layout.block`, `rex.layout.horizontal`, `rex.layout.vertical`
 *   - `rex.session.new_window`, `rex.session.new_split`, `rex.session.open_items`,
 *     `rex.session.set_block_label`, `rex.session.view`, `rex.session.describe_block`
 *   - `rex.ui.pick` (exact `{ id, title, subtitle, detail, icon }` schema), `rex.ui.input`
 *   - `rex.exec`, `rex.json.decode`, `rex.call`, `rex.block.call`, `rex.on`, `rex.log`
 */

import path from 'node:path';

export const REX_TERMINAL_FLAVOR = 'com.superlogical.terminal.shell';

export const WORKSPACE_PRESETS = Object.freeze([
  'full',
  'compact',
  'mcp',
  'data',
  'finance',
  'storefront',
  'edi',
  'swarm',
  'support',
]);

/**
 * Safely quote a string as a Lua 5.1 string literal.
 *
 * @param {unknown} value
 * @returns {string}
 */
export function luaString(value) {
  const s = String(value ?? '');
  return (
    '"' +
    s
      .replace(/\\/g, '\\\\')
      .replace(/"/g, '\\"')
      .replace(/\n/g, '\\n')
      .replace(/\r/g, '\\r')
      .replace(/\t/g, '\\t') +
    '"'
  );
}

/**
 * Render a JS array of strings as a Lua 5.1 array table literal.
 *
 * @param {string[]} items
 * @returns {string}
 */
export function luaStringArray(items) {
  return `{ ${items.map((item) => luaString(item)).join(', ')} }`;
}

/**
 * Build a declarative multi-block workspace plan (used for preview output and
 * Lua script generation).
 *
 * @param {{
 *   dbPath?: string,
 *   cwd?: string,
 *   preset?: 'full' | 'compact' | 'mcp' | 'data',
 *   serverPort?: number,
 *   mcpPort?: number,
 *   apply?: boolean,
 *   strict?: boolean,
 *   statesetBinPrefix?: string,
 * }} [options]
 */
export function buildWorkspacePlan(options = {}) {
  const preset = WORKSPACE_PRESETS.includes(options.preset) ? options.preset : 'full';
  const dbPath = path.resolve(options.dbPath || './store.db');
  const cwd = path.resolve(options.cwd || path.dirname(dbPath));
  const viewsDir = path.join(path.dirname(dbPath), '.stateset-rex', 'views');
  const serverPort = Number.isInteger(options.serverPort) ? options.serverPort : 3847;
  const mcpPort = Number.isInteger(options.mcpPort) ? options.mcpPort : 8090;
  const allowApply = Boolean(options.apply);
  const strict = Boolean(options.strict);

  const serverCommand = ['stateset-server', 'run', '--db', dbPath, '--port', String(serverPort)];
  if (strict) serverCommand.push('--strict');
  if (allowApply) serverCommand.push('--apply');

  const serverViewsCommand = [...serverCommand, '--export-views'];

  const mcpCommand = ['stateset-mcp-http', '--db', dbPath, '--port', String(mcpPort)];
  if (allowApply) mcpCommand.push('--apply');

  const watchCommand = ['stateset-rex', 'watch', '--db', dbPath, '--export-views'];

  const makeChatCommand = (agentName = null) => {
    const cmd = ['stateset-chat', '--db', dbPath, '--rex-context'];
    if (agentName) cmd.push('--agent', agentName);
    if (allowApply) cmd.push('--apply');
    return cmd;
  };
  const chatCommand = makeChatCommand();

  if (preset === 'data') {
    return {
      preset: 'data',
      title: 'StateSet Data + Agent Studio',
      dbPath,
      cwd,
      viewsDir,
      openNonTerminalViews: true,
      openViewGroup: 'dir',
      blocks: [
        {
          id: 'chat',
          label: 'Agent Chat',
          flavor: REX_TERMINAL_FLAVOR,
          command: chatCommand,
          cwd,
        },
        {
          id: 'governance',
          label: 'Governance Watch',
          flavor: REX_TERMINAL_FLAVOR,
          command: watchCommand,
          cwd,
        },
      ],
    };
  }

  if (preset === 'finance') {
    return {
      preset: 'finance',
      title: 'StateSet Finance & AP/AR Cockpit',
      dbPath,
      cwd,
      viewsDir,
      openNonTerminalViews: true,
      openViewGroup: 'finance',
      blocks: [
        {
          id: 'finance-agent',
          label: 'Finance & AP/AR Agent',
          flavor: REX_TERMINAL_FLAVOR,
          command: makeChatCommand('invoices'),
          cwd,
        },
        {
          id: 'governance',
          label: 'Governance Watch',
          flavor: REX_TERMINAL_FLAVOR,
          command: watchCommand,
          cwd,
        },
      ],
    };
  }

  if (preset === 'storefront') {
    return {
      preset: 'storefront',
      title: 'StateSet Storefront + Live Store Studio',
      dbPath,
      cwd,
      viewsDir,
      openNonTerminalViews: true,
      openViewGroup: 'support',
      blocks: [
        {
          id: 'server',
          label: 'iCommerce Server (Live Views)',
          flavor: REX_TERMINAL_FLAVOR,
          command: serverViewsCommand,
          cwd,
        },
        {
          id: 'mcp',
          label: 'MCP HTTP Server',
          flavor: REX_TERMINAL_FLAVOR,
          command: mcpCommand,
          cwd,
        },
        {
          id: 'storefront-shell',
          label: 'Storefront Dev Shell',
          flavor: REX_TERMINAL_FLAVOR,
          command: null,
          cwd,
        },
      ],
    };
  }

  if (preset === 'edi') {
    return {
      preset: 'edi',
      title: 'StateSet EDI & B2B Reconciliation Studio',
      dbPath,
      cwd,
      viewsDir,
      openNonTerminalViews: true,
      openViewGroup: 'edi',
      blocks: [
        {
          id: 'edi-agent',
          label: 'EDI & B2B Reconciler',
          flavor: REX_TERMINAL_FLAVOR,
          command: makeChatCommand('customer-service'),
          cwd,
        },
        {
          id: 'governance',
          label: 'Governance Watch',
          flavor: REX_TERMINAL_FLAVOR,
          command: watchCommand,
          cwd,
        },
      ],
    };
  }

  if (preset === 'swarm') {
    return {
      preset: 'swarm',
      title: 'StateSet Multi-Agent Commerce Swarm',
      dbPath,
      cwd,
      viewsDir,
      openNonTerminalViews: true,
      openViewGroup: 'ops',
      blocks: [
        {
          id: 'orders-agent',
          label: 'Orders & Support Agent',
          flavor: REX_TERMINAL_FLAVOR,
          command: makeChatCommand('orders'),
          cwd,
        },
        {
          id: 'finance-agent',
          label: 'Finance & AP/AR Agent',
          flavor: REX_TERMINAL_FLAVOR,
          command: makeChatCommand('invoices'),
          cwd,
        },
        {
          id: 'ops-agent',
          label: 'Inventory & Ops Agent',
          flavor: REX_TERMINAL_FLAVOR,
          command: makeChatCommand('inventory'),
          cwd,
        },
        {
          id: 'governance',
          label: 'Governance Watch',
          flavor: REX_TERMINAL_FLAVOR,
          command: watchCommand,
          cwd,
        },
      ],
    };
  }

  if (preset === 'support') {
    return {
      preset: 'support',
      title: 'StateSet Customer Support & Explain Studio',
      dbPath,
      cwd,
      viewsDir,
      openNonTerminalViews: true,
      openViewGroup: 'support',
      blocks: [
        {
          id: 'support-agent',
          label: 'Customer Support Agent',
          flavor: REX_TERMINAL_FLAVOR,
          command: makeChatCommand('customer-service'),
          cwd,
        },
        {
          id: 'governance',
          label: 'Governance Watch',
          flavor: REX_TERMINAL_FLAVOR,
          command: watchCommand,
          cwd,
        },
      ],
    };
  }

  if (preset === 'compact') {
    return {
      preset,
      title: 'StateSet Commerce (Compact)',
      dbPath,
      cwd,
      viewsDir,
      blocks: [
        {
          id: 'governance',
          label: 'Governance Watch',
          flavor: REX_TERMINAL_FLAVOR,
          command: watchCommand,
          cwd,
        },
        {
          id: 'chat',
          label: 'Agent Chat',
          flavor: REX_TERMINAL_FLAVOR,
          command: chatCommand,
          cwd,
        },
      ],
    };
  }

  if (preset === 'mcp') {
    return {
      preset,
      title: 'StateSet MCP Command Center',
      dbPath,
      cwd,
      viewsDir,
      blocks: [
        {
          id: 'mcp',
          label: 'MCP HTTP Server',
          flavor: REX_TERMINAL_FLAVOR,
          command: mcpCommand,
          cwd,
        },
        {
          id: 'governance',
          label: 'Governance Watch',
          flavor: REX_TERMINAL_FLAVOR,
          command: watchCommand,
          cwd,
        },
        {
          id: 'shell',
          label: 'Store Shell',
          flavor: REX_TERMINAL_FLAVOR,
          command: null,
          cwd,
        },
      ],
    };
  }

  return {
    preset: 'full',
    title: 'StateSet Commerce Command Center',
    dbPath,
    cwd,
    viewsDir,
    blocks: [
      {
        id: 'server',
        label: 'iCommerce Server',
        flavor: REX_TERMINAL_FLAVOR,
        command: serverCommand,
        cwd,
      },
      {
        id: 'governance',
        label: 'Governance Watch',
        flavor: REX_TERMINAL_FLAVOR,
        command: watchCommand,
        cwd,
      },
      {
        id: 'chat',
        label: 'Agent Chat',
        flavor: REX_TERMINAL_FLAVOR,
        command: chatCommand,
        cwd,
      },
      {
        id: 'shell',
        label: 'Store Shell',
        flavor: REX_TERMINAL_FLAVOR,
        command: null,
        cwd,
      },
    ],
  };
}

/**
 * Generate a standalone Lua 5.1 script runnable with `rex do <script.lua>` that
 * opens the multi-block StateSet Commerce layout in the active/target Rex session.
 *
 * When `preset === 'data'`, exports live CSV/JSON views first and invokes
 * `session.open_items` so a native non-terminal Files / Data block opens right
 * beside the `Agent Chat` block (falling back cleanly if no non-terminal block
 * plugin is loaded yet).
 *
 * @param {ReturnType<typeof buildWorkspacePlan> & { sessionId?: string | null }} plan
 * @returns {string}
 */
export function generateWorkspaceLuaScript(plan) {
  const { preset, title, cwd, dbPath, viewsDir, blocks, sessionId = null } = plan;

  const blockNode = (blk) => {
    const opts = [`cwd = ${luaString(blk.cwd || cwd)}`, `exit = { on_completion = false }`];
    if (Array.isArray(blk.command) && blk.command.length > 0) {
      opts.push(`command = ${luaStringArray(blk.command)}`);
    }
    return `rex.layout.block{
      flavor = ${luaString(blk.flavor || REX_TERMINAL_FLAVOR)},
      label = ${luaString(blk.label)},
      options = { ${opts.join(', ')} },
    }`;
  };

  let layoutExpr;
  if (
    preset === 'compact' ||
    preset === 'data' ||
    preset === 'finance' ||
    preset === 'edi' ||
    preset === 'support'
  ) {
    layoutExpr = `rex.layout.vertical(0.70,
      ${blockNode(blocks[0])},
      ${blockNode(blocks[1])}
    )`;
  } else if (preset === 'mcp' || preset === 'storefront') {
    layoutExpr = `rex.layout.horizontal(0.55,
      rex.layout.vertical(0.55,
        ${blockNode(blocks[0])},
        ${blockNode(blocks[1])}
      ),
      ${blockNode(blocks[2])}
    )`;
  } else {
    layoutExpr = `rex.layout.horizontal(0.55,
      rex.layout.vertical(0.55,
        ${blockNode(blocks[0])},
        ${blockNode(blocks[1])}
      ),
      rex.layout.vertical(0.65,
        ${blockNode(blocks[2])},
        ${blockNode(blocks[3])}
      )
    )`;
  }

  const sessionArg = sessionId ? `  session_id = ${luaString(sessionId)},\n` : '';
  const viewTarget = plan.openViewGroup || 'dir';
  const groupFileMap = {
    finance: ['bills.csv', 'invoices.csv', 'trial-balance.csv'],
    ops: ['orders.csv', 'inventory.csv', 'low-stock.csv', 'returns.csv'],
    support: ['customers.csv', 'orders.csv', 'returns.csv', 'carts.csv'],
    forensics: ['audit-summary.json', 'audit-receipts.csv', 'outbox-dlq.csv', 'approvals.csv'],
    edi: ['edi-documents.csv', 'orders.csv', 'bills.csv'],
  };
  const openItemList = Object.hasOwn(groupFileMap, viewTarget)
    ? groupFileMap[viewTarget].map((f) => path.join(viewsDir, f))
    : [viewsDir];
  const openViewsTail = plan.openNonTerminalViews
    ? `
-- Materialize live CSV/JSON store views and open them beside the agent in a
-- native non-terminal Rex Files/Data block when a compatible creator is available.
local exp_args = { "stateset-rex", "export-views", "--db", ${luaString(dbPath)}, "--json" }
if ${luaString(viewTarget)} ~= "dir" then
  table.insert(exp_args, "--only")
  table.insert(exp_args, ${luaString(viewTarget)})
end
rex.exec(exp_args, { timeout = 15 })
local target_session = ${sessionId ? luaString(sessionId) : 'rex.session_id'}
if target_session then
  local ok_open, open_err = pcall(rex.call, "session.open_items", {
    session_id = target_session,
    items = ${luaStringArray(openItemList)},
    index = 0,
    direction = "horizontal",
  })
  if not ok_open then
    rex.log("info", "Non-terminal data block skipped (install a Rex file/data block plugin): " .. tostring(open_err))
  end
end
`
    : '';

  return `-- Auto-generated StateSet iCommerce Rex workspace script (${preset})
local win = rex.session.new_window{
${sessionArg}  title = ${luaString(title)},
  layout = ${layoutExpr},
}
if win and win.window_id then
  rex.log("Opened StateSet Commerce workspace (" .. ${luaString(preset)} .. ") window " .. tostring(win.window_id))
end
${openViewsTail}`;
}

/**
 * Generate the reusable `stateset.lua` module installed into `~/.config/rex/stateset.lua`.
 *
 * Uses verified Rex 1.0.1+ Lua 5.1 APIs:
 *   - `rex.ui.pick` items use `{ id, title, subtitle, detail, icon }` with valid Rex icons
 *   - `rex.action` uses `name`, `title`, `description`, `category`, `keywords`, `args`, `run`
 *   - `rex.bind` uses `>` key sequence syntax (`"ctrl+g > w"`)
 *   - `rex.set("resume.trust.stateset_*", { command = { ... }, dir = ... })`
 *   - `session.open_items` for non-terminal Files / Table / Data Viewer blocks
 *
 * @param {{
 *   dbPath?: string,
 *   serverUrl?: string | null,
 *   operator?: string,
 *   rexCliBin?: string,
 * }} [defaults]
 * @returns {string}
 */
export function generateStatesetLuaModule(defaults = {}) {
  const defaultDb = path.resolve(defaults.dbPath || './store.db');
  const defaultOperator = defaults.operator || 'operator:rex';
  const defaultServerUrl = defaults.serverUrl || 'http://127.0.0.1:3847';
  const defaultRexBin = defaults.rexCliBin || 'stateset-rex';

  return `-- StateSet iCommerce integration module for Superlogical Rex (Rex 1.0.1+)
-- Generated by stateset-rex. Load from ~/.config/rex/init.lua:
--
--   require("stateset").setup({
--     db = ${luaString(defaultDb)},
--     operator = ${luaString(defaultOperator)},
--     -- trust_resume = true, -- opt in to automatic OSC 7577 resume for StateSet blocks
--     -- bind_keys = false,   -- set true to bind default ctrl+g > ... shortcuts
--   })

local M = {}

local SHELL_FLAVOR = ${luaString(REX_TERMINAL_FLAVOR)}

local function build_argv(cfg, subcommand_args)
  local argv = { cfg.bin or ${luaString(defaultRexBin)} }
  for _, a in ipairs(subcommand_args) do
    table.insert(argv, a)
  end
  if cfg.db and cfg.db ~= "" then
    table.insert(argv, "--db")
    table.insert(argv, cfg.db)
  end
  return argv
end

local function exec_json(cfg, subcommand_args)
  local argv = build_argv(cfg, subcommand_args)
  table.insert(argv, "--json")
  local res, err = rex.exec(argv, { timeout = cfg.timeout or 15 })
  if not res then
    return nil, "Failed to run stateset-rex: " .. tostring(err)
  end
  if not res.ok then
    local detail = (res.stderr and res.stderr ~= "") and res.stderr or res.stdout
    return nil, "stateset-rex exited " .. tostring(res.code) .. ": " .. tostring(detail)
  end
  local decoded, derr = rex.json.decode(res.stdout)
  if not decoded then
    return nil, "Invalid JSON from stateset-rex: " .. tostring(derr)
  end
  return decoded, nil
end

local function parent_dir(filepath)
  if not filepath or filepath == "" then return nil end
  local dir = string.match(filepath, "^(.*)[/\\\\][^/\\\\]+$")
  return dir or "."
end

local function open_items_beside(ctx, items, direction)
  local req = {
    session_id = ctx.session_id,
    items = items,
    index = 0,
    direction = direction or "horizontal",
  }
  if ctx.block_id then
    req.opener = ctx.block_id
  end
  local res, err = rex.call("session.open_items", req)
  if not res then
    rex.log("warn", "session.open_items failed (ensure a Rex file/table block plugin is active): " .. tostring(err))
    return nil, err
  end
  return res, nil
end

local function build_workspace_layout(cfg, preset)
  local db = cfg.db
  local cwd = cfg.cwd or parent_dir(db)
  local server_cmd = { "stateset-server", "run", "--db", db, "--port", tostring(cfg.server_port or 3847) }
  if cfg.strict then table.insert(server_cmd, "--strict") end
  if cfg.apply then table.insert(server_cmd, "--apply") end

  local mcp_cmd = { "stateset-mcp-http", "--db", db, "--port", tostring(cfg.mcp_port or 8090) }
  if cfg.apply then table.insert(mcp_cmd, "--apply") end

  local watch_cmd = { cfg.bin or ${luaString(defaultRexBin)}, "watch", "--db", db, "--export-views" }
  local function make_chat_cmd(agent_name)
    local cmd = { "stateset-chat", "--db", db, "--rex-context" }
    if agent_name and agent_name ~= "" then
      table.insert(cmd, "--agent")
      table.insert(cmd, agent_name)
    end
    if cfg.apply then table.insert(cmd, "--apply") end
    return cmd
  end
  local chat_cmd = make_chat_cmd(nil)
  local server_views_cmd = { "stateset-server", "run", "--db", db, "--port", tostring(cfg.server_port or 3847), "--export-views" }
  if cfg.strict then table.insert(server_views_cmd, "--strict") end
  if cfg.apply then table.insert(server_views_cmd, "--apply") end

  local function block(label, cmd)
    local opts = { cwd = cwd, exit = { on_completion = false } }
    if cmd then opts.command = cmd end
    return rex.layout.block{
      flavor = SHELL_FLAVOR,
      label = label,
      options = opts,
    }
  end

  if preset == "data" then
    return rex.layout.vertical(0.70,
      block("Agent Chat", chat_cmd),
      block("Governance Watch", watch_cmd)
    )
  elseif preset == "finance" then
    return rex.layout.vertical(0.70,
      block("Finance & AP/AR Agent", make_chat_cmd("invoices")),
      block("Governance Watch", watch_cmd)
    )
  elseif preset == "edi" then
    return rex.layout.vertical(0.70,
      block("EDI & B2B Reconciler", make_chat_cmd("customer-service")),
      block("Governance Watch", watch_cmd)
    )
  elseif preset == "support" then
    return rex.layout.vertical(0.70,
      block("Customer Support Agent", make_chat_cmd("customer-service")),
      block("Governance Watch", watch_cmd)
    )
  elseif preset == "storefront" then
    return rex.layout.horizontal(0.55,
      rex.layout.vertical(0.55,
        block("iCommerce Server (Live Views)", server_views_cmd),
        block("MCP HTTP Server", mcp_cmd)
      ),
      block("Storefront Dev Shell", nil)
    )
  elseif preset == "swarm" then
    return rex.layout.horizontal(0.50,
      rex.layout.vertical(0.50,
        block("Orders & Support Agent", make_chat_cmd("orders")),
        block("Finance & AP/AR Agent", make_chat_cmd("invoices"))
      ),
      rex.layout.vertical(0.50,
        block("Inventory & Ops Agent", make_chat_cmd("inventory")),
        block("Governance Watch", watch_cmd)
      )
    )
  elseif preset == "compact" then
    return rex.layout.horizontal(0.45,
      block("Governance Watch", watch_cmd),
      block("Agent Chat", chat_cmd)
    )
  elseif preset == "mcp" then
    return rex.layout.horizontal(0.55,
      rex.layout.vertical(0.55,
        block("MCP HTTP Server", mcp_cmd),
        block("Governance Watch", watch_cmd)
      ),
      block("Store Shell", nil)
    )
  end

  return rex.layout.horizontal(0.55,
    rex.layout.vertical(0.55,
      block("iCommerce Server", server_cmd),
      block("Governance Watch", watch_cmd)
    ),
    rex.layout.vertical(0.65,
      block("Agent Chat", chat_cmd),
      block("Store Shell", nil)
    )
  )
end

-- Direct helpers (so stateset_attention can open approval/outbox pickers directly
-- without violating Rex's rule against rex.ui.pick inside rex.invoke).
local function run_approvals_flow(cfg)
  local data, err = exec_json(cfg, { "approvals", "list", "--status", "pending" })
  if not data then
    rex.log("error", tostring(err))
    return
  end
  local approvals = data.approvals or {}
  if #approvals == 0 then
    rex.log("info", "StateSet: no pending approval requests.")
    return
  end

  local items = {}
  for _, req in ipairs(approvals) do
    local amount = req.amountExact and (req.amountExact .. " " .. (req.currency or "")) or ""
    table.insert(items, {
      id = req.id,
      title = tostring(req.commandType),
      subtitle = "by " .. tostring(req.requestedBy) .. " | " .. tostring(req.reason or req.scope or req.id),
      detail = amount ~= "" and amount or req.status,
      icon = "star",
    })
  end

  local selected_id = rex.ui.pick{
    title = "Pending Trust Kernel Approvals (" .. tostring(#items) .. ")",
    placeholder = "Select an approval request to decide...",
    items = items,
  }
  if not selected_id then return end

  local decision = rex.ui.pick{
    title = "Decision for " .. string.sub(selected_id, 1, 12),
    items = {
      { id = "approve", title = "Approve Request", subtitle = "Commit approval as " .. cfg.operator, icon = "star" },
      { id = "deny", title = "Deny Request", subtitle = "Reject fail-closed as " .. cfg.operator, icon = "tag" },
      { id = "preview", title = "Preview Only", subtitle = "Show decision preview without mutating store", icon = "document" },
    },
  }
  if not decision then return end

  local note = rex.ui.input{
    title = "Decision Note (optional)",
    placeholder = "Reason recorded in Trust Kernel audit log",
  }

  local sub = { "approvals", decision == "deny" and "deny" or "approve", selected_id, "--by", cfg.operator }
  if note and note ~= "" then
    table.insert(sub, "--note")
    table.insert(sub, note)
  end
  if decision ~= "preview" then
    table.insert(sub, "--apply")
  end

  local outcome, derr = exec_json(cfg, sub)
  if not outcome then
    rex.log("error", "StateSet approval failed: " .. tostring(derr))
    return
  end
  rex.log("info", "StateSet approval " .. tostring(decision) .. " (" .. selected_id .. "): " .. tostring(outcome.status or outcome.mode))
end

local function run_outbox_flow(cfg)
  local data, err = exec_json(cfg, { "outbox", "dead-letters" })
  if not data then
    rex.log("error", tostring(err))
    return
  end
  local events = data.deadLetters or {}
  local health = data.health or {}
  if #events == 0 then
    rex.log("info", "StateSet outbox healthy: ready=" .. tostring(health.ready or 0) .. " published=" .. tostring(health.published or 0) .. " deadLettered=0")
    return
  end

  local items = {}
  for _, ev in ipairs(events) do
    table.insert(items, {
      id = ev.id,
      title = tostring(ev.eventType),
      subtitle = tostring(ev.aggregateType) .. ":" .. string.sub(tostring(ev.aggregateId), 1, 8) .. " | " .. tostring(ev.lastError or "dead-lettered"),
      detail = "attempts=" .. tostring(ev.attempts or 0),
      icon = "clock",
    })
  end

  local event_id = rex.ui.pick{
    title = "Dead-Lettered Outbox Events (" .. tostring(#items) .. ")",
    placeholder = "Select an event to redrive...",
    items = items,
  }
  if not event_id then return end

  local mode = rex.ui.pick{
    title = "Redrive " .. string.sub(event_id, 1, 12),
    items = {
      { id = "apply", title = "Redrive Now (Reset Attempts)", subtitle = "Return dead-lettered event to ready queue", icon = "server" },
      { id = "preview", title = "Preview Only", subtitle = "Show redrive preview without mutating store", icon = "document" },
    },
  }
  if not mode then return end

  local sub = { "outbox", "redrive", event_id, "--reset-attempts" }
  if mode == "apply" then table.insert(sub, "--apply") end

  local outcome, rerr = exec_json(cfg, sub)
  if not outcome then
    rex.log("error", "StateSet outbox redrive failed: " .. tostring(rerr))
    return
  end
  rex.log("info", "StateSet outbox redrive " .. event_id .. ": redriven=" .. tostring(outcome.redriven))
end

function M.setup(opts)
  opts = opts or {}
  local cfg = {
    db = opts.db or ${luaString(defaultDb)},
    cwd = opts.cwd,
    server_url = opts.server_url or ${luaString(defaultServerUrl)},
    server_port = opts.server_port or 3847,
    mcp_port = opts.mcp_port or 8090,
    operator = opts.operator or ${luaString(defaultOperator)},
    bin = opts.bin or ${luaString(defaultRexBin)},
    apply = opts.apply == true,
    strict = opts.strict == true,
    timeout = opts.timeout or 15,
    trust_resume = opts.trust_resume == true,
    bind_keys = opts.bind_keys == true,
    stores = opts.stores or {},
  }

  local function register_resume_trust(prefix, base_dir)
    if not (rex.set and rex.match and base_dir) then return end
    rex.set("resume.trust." .. prefix .. "_server", {
      command = { "stateset-server", "run", "--db", rex.match.under(base_dir) },
      dir = base_dir,
    })
    rex.set("resume.trust." .. prefix .. "_chat", {
      command = { "stateset-chat", "--db", rex.match.under(base_dir) },
      dir = base_dir,
    })
    rex.set("resume.trust." .. prefix .. "_mcp_http", {
      command = { "stateset-mcp-http", "--db", rex.match.under(base_dir) },
      dir = base_dir,
    })
    rex.set("resume.trust." .. prefix .. "_rex", {
      command = { cfg.bin or ${luaString(defaultRexBin)}, "watch", "--db", rex.match.under(base_dir) },
      dir = base_dir,
    })
  end

  -- Optional OSC 7577 resume trust rules so Rex resumes StateSet blocks automatically
  if cfg.trust_resume then
    register_resume_trust("stateset", cfg.cwd or parent_dir(cfg.db) or "~")
    for idx, store in ipairs(cfg.stores) do
      if type(store) == "table" and store.db then
        register_resume_trust("stateset_s" .. tostring(idx), store.cwd or parent_dir(store.db))
      end
    end
  end

  local function open_dataset_or_group(ctx, target, fmt)
    local open_sub = { "open", target, "--format", fmt or "csv" }
    if ctx.session_id then
      table.insert(open_sub, "--session")
      table.insert(open_sub, ctx.session_id)
    end
    if ctx.block_id then
      table.insert(open_sub, "--block")
      table.insert(open_sub, ctx.block_id)
    end
    table.insert(open_sub, "--apply")
    local outcome, err = exec_json(cfg, open_sub)
    if not outcome then
      local exported = exec_json(cfg, { "export-views", "--only", target == "dir" and "all" or target })
      if exported and exported.viewsDir and ctx.session_id then
        open_items_beside(ctx, { exported.viewsDir }, "horizontal")
      else
        rex.log("warn", "Could not open dataset " .. tostring(target) .. ": " .. tostring(err))
      end
      return
    end
    rex.log("info", "Opened live Rex block for " .. tostring(target))
  end

  -- 1. Open multi-block StateSet Commerce Command Center window (9 presets)
  rex.action{
    name = "stateset_workspace",
    title = "StateSet: Open Commerce Workspace",
    description = "Open a multi-block StateSet iCommerce workspace (Data Studio, Finance Cockpit, Support Split, Multi-Agent Swarm, EDI, Storefront, Full, MCP)",
    category = "StateSet",
    keywords = "commerce workspace layout server blocks data studio finance swarm edi support storefront",
    args = { preset = "string?" },
    run = function(ctx, args)
      local preset = args and args.preset
      if not preset then
        preset = rex.ui.pick{
          title = "StateSet Workspace Layout (" .. (cfg.apply and "APPLY" or "PREVIEW") .. ")",
          placeholder = "Choose a multi-block preset...",
          items = {
            { id = "data", title = "Data + Agent Studio", subtitle = "Non-terminal Store Data/Files block beside Agent Chat + Governance Watch", detail = "non-terminal", icon = "database" },
            { id = "finance", title = "Finance & AP/AR Cockpit", subtitle = "bills.csv + invoices.csv + trial-balance.csv beside Finance Agent & Watch", detail = "AP/AR/GL", icon = "document" },
            { id = "support", title = "Customer Support & Explain Split", subtitle = "customers.csv + orders.csv + returns.csv beside Support Agent", detail = "explain", icon = "person" },
            { id = "swarm", title = "Multi-Agent Commerce Swarm", subtitle = "Orders + Finance + Inventory/Ops agents + Governance Watch in one window", detail = "4 agents", icon = "star" },
            { id = "edi", title = "EDI & B2B Reconciliation Studio", subtitle = "edi-documents.csv + bills.csv + orders.csv beside X12 EDI Reconciler", detail = "X12 EDI", icon = "folder" },
            { id = "storefront", title = "Storefront + Live Store Studio", subtitle = "iCommerce Server (--export-views) + MCP HTTP + Storefront Shell + live carts/orders", detail = "live dev", icon = "globe" },
            { id = "full", title = "Full Command Center", subtitle = "iCommerce Server + Governance Watch + Agent Chat + Store Shell", detail = "4 blocks", icon = "server" },
            { id = "compact", title = "Compact Ops", subtitle = "Governance Watch + Agent Chat", detail = "2 blocks", icon = "terminal" },
            { id = "mcp", title = "MCP HTTP Stack", subtitle = "MCP HTTP Server + Governance Watch + Store Shell", detail = "3 blocks", icon = "globe" },
          },
        }
      end
      if not preset then return end

      local win = rex.session.new_window{
        title = "StateSet Commerce (" .. preset .. ")",
        layout = build_workspace_layout(cfg, preset),
      }
      local preset_views = {
        data = "dir",
        finance = "finance",
        support = "support",
        edi = "edi",
        storefront = "support",
        swarm = "ops",
      }
      if preset_views[preset] and win and ctx.session_id then
        open_dataset_or_group(ctx, preset_views[preset], "csv")
      end
    end,
  }

  -- 2. Open Live Store Data in a Native Non-Terminal Rex Block (14 datasets + 5 groups)
  rex.action{
    name = "stateset_open_data",
    title = "StateSet: Open Live Store Data Block",
    description = "Export live store views and open Orders, Inventory, Low Stock, Bills, Invoices, Trial Balance, Carts, EDI, or Audit Receipts beside your agent",
    category = "StateSet",
    keywords = "non-terminal table csv json data block orders inventory bills invoices trial-balance edi audit carts low-stock",
    args = { dataset = "string?", format = "string?" },
    run = function(ctx, args)
      local dataset = args and args.dataset
      if not dataset then
        dataset = rex.ui.pick{
          title = "Open Live Store Data in Non-Terminal Block",
          placeholder = "Choose a live commerce table, group, or folder...",
          items = {
            { id = "orders", title = "Orders (orders.csv)", subtitle = "Live orders with exact decimal totals & fulfillment status", detail = "CSV", icon = "package" },
            { id = "returns", title = "Returns (returns.csv)", subtitle = "Return requests, dispositions & refund amounts", detail = "CSV", icon = "tag" },
            { id = "inventory", title = "Inventory (inventory.csv)", subtitle = "SKUs, on-hand, allocated, available & reorder points", detail = "CSV", icon = "database" },
            { id = "low-stock", title = "Low-Stock Exceptions (low-stock.csv)", subtitle = "SKUs below reorder point with exact deficit", detail = "CSV", icon = "clock" },
            { id = "bills", title = "AP Bills (bills.csv)", subtitle = "Supplier bills, due dates, paid & balance due", detail = "Finance", icon = "document" },
            { id = "invoices", title = "AR Invoices (invoices.csv)", subtitle = "Customer invoices, status & balance due", detail = "Finance", icon = "document" },
            { id = "trial-balance", title = "GL Trial Balance (trial-balance.csv)", subtitle = "General ledger accounts & exact balances", detail = "Finance", icon = "database" },
            { id = "audit-receipts", title = "Kernel Audit Receipts (audit-receipts.csv)", subtitle = "Sealed execution receipts, policy decisions & SHA-256 hashes", detail = "Forensics", icon = "star" },
            { id = "approvals", title = "Trust Kernel Approvals (approvals.csv)", subtitle = "Pending & decided agent approval requests", detail = "CSV", icon = "star" },
            { id = "outbox", title = "Outbox Dead Letters (outbox-dlq.csv)", subtitle = "Dead-lettered events awaiting redrive", detail = "CSV", icon = "clock" },
            { id = "customers", title = "Customers (customers.csv)", subtitle = "Customer directory & statuses", detail = "CSV", icon = "person" },
            { id = "carts", title = "Active Carts (carts.csv)", subtitle = "Live shopping carts & checkout totals", detail = "CSV", icon = "package" },
            { id = "edi", title = "EDI Documents (edi-documents.csv)", subtitle = "Inbound/outbound X12 850/810/856/997 documents", detail = "B2B", icon = "folder" },
            { id = "audit", title = "Audit Chain Summary (audit-summary.json)", subtitle = "Live KernelAudit verification report", detail = "JSON", icon = "document" },
            { id = "dir", title = "All Live Store Views Folder", subtitle = "Open .stateset-rex/views/ in a Rex Files block", detail = "Folder", icon = "folder" },
          },
        }
      end
      if not dataset then return end

      open_dataset_or_group(ctx, dataset, (args and args.format) or "csv")
    end,
  }

  -- 3. Open Store Files Directory in a Native Non-Terminal Rex Files Block
  rex.action{
    name = "stateset_browse_store",
    title = "StateSet: Open Store Files Block",
    description = "Open the live materialized store views & commerce directory in a non-terminal Rex Files block",
    category = "StateSet",
    keywords = "files browser folder directory non-terminal",
    run = function(ctx)
      local exported, err = exec_json(cfg, { "export-views" })
      if not exported or not exported.viewsDir then
        rex.log("error", "Failed to materialize store views: " .. tostring(err))
        return
      end
      open_items_beside(ctx, { exported.viewsDir }, "horizontal")
    end,
  }

  -- 4. Send Neighbor Non-Terminal Block Selection Directly to Focused Agent Block
  rex.action{
    name = "stateset_send_selection",
    title = "StateSet: Send Neighbor Selection to Agent",
    description = "Read what is selected in neighboring Rex data/file blocks, hydrate live store entities, and paste context into the agent block",
    category = "StateSet",
    keywords = "selection context neighbor non-terminal agent paste",
    run = function(ctx)
      local sub = { "context", "--prompt" }
      if ctx.session_id then
        table.insert(sub, "--session")
        table.insert(sub, ctx.session_id)
      end
      if ctx.block_id then
        table.insert(sub, "--block")
        table.insert(sub, ctx.block_id)
      end
      local argv = build_argv(cfg, sub)
      local res, err = rex.exec(argv, { timeout = cfg.timeout or 15 })
      if not res or not res.ok then
        rex.log("warn", "Could not inspect neighbor block selection: " .. tostring(err or (res and res.stderr)))
        return
      end
      local text = res.stdout or ""
      if text == "" then
        rex.log("info", "StateSet: no active selection found in neighboring blocks.")
        return
      end
      if ctx.block_id then
        local ok = pcall(rex.block.call, "com.superlogical.terminal", "input", {
          session_id = ctx.session_id,
          block_id = ctx.block_id,
          parts = { { paste = text } },
        })
        if ok then
          rex.log("info", "Injected Rex neighbor selection context into focused terminal block.")
          return
        end
      end
      rex.log("info", text)
    end,
  }

  -- 5. Interactive Trust Kernel Approval Queue (Cmd+K on Mac / iOS)
  rex.action{
    name = "stateset_approvals",
    title = "StateSet: Review Pending Approvals",
    description = "Inspect, approve, or deny pending Trust Kernel approval requests",
    category = "StateSet",
    keywords = "approvals governance trust kernel approve deny",
    run = function(ctx)
      run_approvals_flow(cfg)
    end,
  }

  -- 6. Durable Outbox Dead-Letter Queue Inspector & Redrive
  rex.action{
    name = "stateset_outbox",
    title = "StateSet: Outbox Dead-Letter Queue",
    description = "Inspect outbox delivery health and redrive dead-lettered events",
    category = "StateSet",
    keywords = "outbox dlq dead-letter redrive events",
    run = function(ctx)
      run_outbox_flow(cfg)
    end,
  }

  -- 7. Store Attention Triage (Approvals + Outbox DLQ + Low Stock + Pending Returns)
  rex.action{
    name = "stateset_attention",
    title = "StateSet: Store Attention Triage",
    description = "Review pending approvals, dead-lettered outbox events, low stock, and returns",
    category = "StateSet",
    keywords = "attention alerts triage inventory returns",
    run = function(ctx)
      local data, err = exec_json(cfg, { "attention" })
      if not data then
        rex.log("error", tostring(err))
        return
      end
      local alerts = data.items or {}
      if #alerts == 0 then
        rex.log("info", "StateSet store healthy — zero open attention items.")
        return
      end

      local items = {}
      for _, alert in ipairs(alerts) do
        table.insert(items, {
          id = alert.kind,
          title = tostring(alert.label),
          subtitle = tostring(alert.summary or ""),
          detail = tostring(alert.count),
          icon = alert.kind == "pending-approvals" and "star" or "clock",
        })
      end

      local kind = rex.ui.pick{
        title = "StateSet Attention (" .. tostring(data.totalAttention or #items) .. " total)",
        placeholder = "Select an operational category...",
        items = items,
      }
      if not kind then return end

      if kind == "pending-approvals" then
        run_approvals_flow(cfg)
      elseif kind == "outbox-dead-letters" then
        run_outbox_flow(cfg)
      else
        local cwd = cfg.cwd or parent_dir(cfg.db)
        rex.session.new_split{
          direction = "right",
          layout = rex.layout.block{
            flavor = SHELL_FLAVOR,
            label = "StateSet: " .. kind,
            options = {
              cwd = cwd,
              command = { "stateset-chat", "--db", cfg.db, "--rex-context" },
              exit = { on_completion = false },
            },
          },
        }
      end
    end,
  }

  -- 8. Quick Order Lookup
  rex.action{
    name = "stateset_orders",
    title = "StateSet: Recent Orders",
    description = "Browse recent orders in the embedded store",
    category = "StateSet",
    keywords = "orders lookup shipping fulfillment",
    run = function(ctx)
      local data, err = exec_json(cfg, { "orders", "--limit", "25" })
      if not data then
        rex.log("error", tostring(err))
        return
      end
      local orders = data.orders or {}
      if #orders == 0 then
        rex.log("info", "StateSet: no orders found in " .. cfg.db)
        return
      end

      local items = {}
      for _, ord in ipairs(orders) do
        table.insert(items, {
          id = ord.id,
          title = tostring(ord.orderNumber or ord.id),
          subtitle = "status=" .. tostring(ord.status or "unknown") .. " | payment=" .. tostring(ord.paymentStatus or "unknown"),
          detail = tostring(ord.totalAmountExact or ord.totalAmount or "0.00") .. " " .. tostring(ord.currency or "USD"),
          icon = "package",
        })
      end

      local selected = rex.ui.pick{
        title = "Recent Orders (" .. tostring(#items) .. ")",
        placeholder = "Pick an order to inspect in a split...",
        items = items,
      }
      if not selected then return end

      local cwd = cfg.cwd or parent_dir(cfg.db)
      rex.session.new_split{
        direction = "right",
        layout = rex.layout.block{
          flavor = SHELL_FLAVOR,
          label = "Order " .. string.sub(selected, 1, 8),
          options = {
            cwd = cwd,
            command = { "stateset-orders", "--db", cfg.db, "inspect order " .. selected },
            exit = { on_completion = false },
          },
        },
      }
    end,
  }

  -- 9. Split a Scoped Commerce Agent Pane Beside Focused Block
  rex.action{
    name = "stateset_agent_split",
    title = "StateSet: Split Commerce Agent",
    description = "Open an interactive StateSet commerce agent split (selection-aware) beside the current block",
    category = "StateSet",
    keywords = "agent chat split pane commerce context",
    args = { mode = "string?" },
    run = function(ctx, args)
      local mode = args and args.mode
      if not mode then
        mode = rex.ui.pick{
          title = "Agent Split Mode",
          items = {
            { id = "preview", title = "Interactive Chat (Preview + Rex Context)", subtitle = "Safe read/preview-only agent that reads sibling block selections", detail = "safe", icon = "terminal" },
            { id = "watch", title = "Governance Watch Block", subtitle = "Live OSC 7501 approvals & outbox monitor + live CSV/JSON views", detail = "live", icon = "database" },
            { id = "apply", title = "Interactive Chat (--apply + Rex Context)", subtitle = "Write-enabled agent session with confirmation prompts", detail = "write", icon = "gear" },
          },
        }
      end
      if not mode then return end

      local cmd
      local label
      if mode == "watch" then
        cmd = { cfg.bin or ${luaString(defaultRexBin)}, "watch", "--db", cfg.db, "--export-views" }
        label = "Governance Watch"
      else
        cmd = { "stateset-chat", "--db", cfg.db, "--rex-context" }
        if mode == "apply" then table.insert(cmd, "--apply") end
        label = mode == "apply" and "Agent Chat (--apply)" or "Agent Chat (Preview)"
      end

      rex.session.new_split{
        direction = "right",
        layout = rex.layout.block{
          flavor = SHELL_FLAVOR,
          label = label,
          options = {
            cwd = cfg.cwd or parent_dir(cfg.db),
            command = cmd,
            exit = { on_completion = false },
          },
        },
      }
    end,
  }

  -- 10. Offline Tamper-Evident Audit Chain Verification
  rex.action{
    name = "stateset_audit_verify",
    title = "StateSet: Verify Audit Chain",
    description = "Verify cryptographic integrity of the embedded store's Trust Kernel audit chain",
    category = "StateSet",
    keywords = "audit verify chain integrity trust kernel forensics",
    run = function(ctx)
      local data, err = exec_json(cfg, { "audit", "verify" })
      if not data then
        rex.log("error", "Audit verification failed: " .. tostring(err))
        return
      end
      if data.valid then
        rex.log("info", "StateSet audit chain VALID (" .. tostring(data.entriesChecked or 0) .. " entries checked)")
      else
        rex.log("error", "StateSet audit chain INVALID: " .. tostring(data.error or "mismatch detected"))
      end
    end,
  }

  -- 11. Interactive Finance & AP/AR Cockpit + Forensics Picker
  rex.action{
    name = "stateset_open_finance",
    title = "StateSet: Finance & Forensics Views",
    description = "Open AP bills, AR invoices, GL trial balance, kernel audit receipts, or launch the Finance Cockpit",
    category = "StateSet",
    keywords = "finance ap ar bills invoices trial balance gl close forensics receipts",
    run = function(ctx)
      local choice = rex.ui.pick{
        title = "Finance & Forensics Views",
        placeholder = "Choose a live finance table or cockpit...",
        items = {
          { id = "finance", title = "All Finance Tables (bills + invoices + trial-balance)", subtitle = "Open all 3 live finance CSVs beside your agent", detail = "3 views", icon = "database" },
          { id = "bills", title = "AP Bills (bills.csv)", subtitle = "Supplier bills for 3-way match & approval", detail = "AP", icon = "document" },
          { id = "invoices", title = "AR Invoices (invoices.csv)", subtitle = "Customer invoices, aging & dunning", detail = "AR", icon = "document" },
          { id = "trial-balance", title = "GL Trial Balance (trial-balance.csv)", subtitle = "General ledger accounts & balanced check", detail = "GL", icon = "database" },
          { id = "audit-receipts", title = "Kernel Audit Receipts (audit-receipts.csv)", subtitle = "Cryptographic receipt chain forensics", detail = "Forensics", icon = "star" },
          { id = "workspace:finance", title = "Launch Finance Cockpit Window", subtitle = "Open dedicated Finance Agent + Watch + live finance tables", detail = "Window", icon = "server" },
        },
      }
      if not choice then return end

      if choice == "workspace:finance" then
        local win = rex.session.new_window{
          title = "StateSet Finance Cockpit",
          layout = build_workspace_layout(cfg, "finance"),
        }
        if win and ctx.session_id then
          open_dataset_or_group(ctx, "finance", "csv")
        end
      else
        open_dataset_or_group(ctx, choice, "csv")
      end
    end,
  }

  -- 12. Customer Support & "Explain Selected Order / Customer" Dossier
  rex.action{
    name = "stateset_explain_selected",
    title = "StateSet: Explain Selected Order / Customer",
    description = "Build a full exact-decimal support dossier from the neighboring Rex selection and open support-dossier.json beside your agent",
    category = "StateSet",
    keywords = "support explain order customer dossier returns lifetime spend",
    args = { target = "string?" },
    run = function(ctx, args)
      local sub = { "explain", "--write-view" }
      local target = args and args.target
      if target and target ~= "" then
        table.insert(sub, target)
      else
        table.insert(sub, "--from-context")
        if ctx.session_id then
          table.insert(sub, "--session")
          table.insert(sub, ctx.session_id)
        end
        if ctx.block_id then
          table.insert(sub, "--block")
          table.insert(sub, ctx.block_id)
        end
      end

      local dossier, err = exec_json(cfg, sub)
      if not dossier then
        local manual = rex.ui.input{
          title = "Order ID/Number or Customer Email",
          placeholder = "e.g. ORD-1001 or ada@example.com",
        }
        if not manual or manual == "" then return end
        dossier, err = exec_json(cfg, { "explain", manual, "--write-view" })
      end
      if not dossier or not dossier.found then
        rex.log("warn", "Support dossier unavailable: " .. tostring((dossier and dossier.error) or err))
        return
      end

      if dossier.filePath and ctx.session_id then
        open_items_beside(ctx, { dossier.filePath }, "horizontal")
      end
      local label = (dossier.order and (dossier.order.orderNumber or dossier.order.id))
        or (dossier.customer and (dossier.customer.email or dossier.customer.id))
        or "subject"
      rex.log("info", "Built support dossier for " .. tostring(label))
    end,
  }

  -- 13. Launch Parallel Multi-Agent Commerce Swarm Window
  rex.action{
    name = "stateset_swarm",
    title = "StateSet: Launch Multi-Agent Commerce Swarm",
    description = "Open Orders, Finance/AP-AR, Inventory/Ops agents and Governance Watch side-by-side on the same store",
    category = "StateSet",
    keywords = "swarm multi-agent parallel orders finance inventory watch",
    run = function(ctx)
      local win = rex.session.new_window{
        title = "StateSet Multi-Agent Swarm",
        layout = build_workspace_layout(cfg, "swarm"),
      }
      if win and ctx.session_id then
        open_dataset_or_group(ctx, "ops", "csv")
      end
    end,
  }

  -- 14. Multi-Store Switcher (switches cfg.db & operator live across all Rex actions)
  rex.action{
    name = "stateset_switch_store",
    title = "StateSet: Switch Store Database",
    description = "Switch the active SQLite store database used by all StateSet Rex actions & workspaces",
    category = "StateSet",
    keywords = "store database switch multi-store db",
    run = function(ctx)
      local items = {}
      for idx, store in ipairs(cfg.stores or {}) do
        if type(store) == "table" and store.db then
          table.insert(items, {
            id = "store:" .. tostring(idx),
            title = tostring(store.name or store.db),
            subtitle = tostring(store.db) .. " | operator=" .. tostring(store.operator or cfg.operator),
            detail = store.apply and "apply" or "preview",
            icon = "database",
          })
        end
      end
      table.insert(items, {
        id = "__custom__",
        title = "Enter Custom Store DB Path...",
        subtitle = "Current: " .. tostring(cfg.db),
        detail = "path",
        icon = "folder",
      })

      local pick = rex.ui.pick{
        title = "Switch Active StateSet Store",
        placeholder = "Choose a store...",
        items = items,
      }
      if not pick then return end

      if pick == "__custom__" then
        local entered = rex.ui.input{
          title = "Path to SQLite Store DB",
          placeholder = tostring(cfg.db),
        }
        if not entered or entered == "" then return end
        cfg.db = entered
        cfg.cwd = parent_dir(entered)
        if cfg.trust_resume then
          register_resume_trust("stateset_custom", cfg.cwd)
        end
      else
        local idx = tonumber(string.match(pick, "^store:(%d+)$"))
        local chosen = idx and cfg.stores[idx]
        if chosen and chosen.db then
          cfg.db = chosen.db
          cfg.cwd = chosen.cwd or parent_dir(chosen.db)
          if chosen.operator then cfg.operator = chosen.operator end
          if chosen.apply ~= nil then cfg.apply = chosen.apply == true end
        end
      end
      rex.log("info", "Switched StateSet store to " .. tostring(cfg.db) .. " (apply=" .. tostring(cfg.apply) .. ")")
    end,
  }

  -- 15. Toggle Preview-Only vs --apply Posture for Spawned Agent/Workspace Blocks
  rex.action{
    name = "stateset_toggle_apply",
    title = "StateSet: Toggle Preview / Apply Mode",
    description = "Switch newly spawned StateSet workspace and agent blocks between safe preview-only and --apply write mode",
    category = "StateSet",
    keywords = "apply preview safety write mode posture toggle",
    run = function(ctx)
      local next_mode = rex.ui.pick{
        title = "Spawned Block Write Posture (currently " .. (cfg.apply and "--apply" or "preview-only") .. ")",
        items = {
          { id = "preview", title = "Preview-Only (Recommended Default)", subtitle = "New agent & server blocks preview writes without mutating store.db", detail = "safe", icon = "document" },
          { id = "apply", title = "Write-Enabled (--apply)", subtitle = "New agent & server blocks may commit mutations (still confirmation/kernel gated)", detail = "write", icon = "gear" },
        },
      }
      if not next_mode then return end
      cfg.apply = next_mode == "apply"
      rex.log("info", "StateSet Rex write posture set to " .. (cfg.apply and "--apply" or "preview-only"))
    end,
  }

  -- 16. Browse & Launch All 100 Executable Rex × iCommerce Playbooks (10 domains x 10 workflows)
  rex.action{
    name = "stateset_playbooks",
    title = "StateSet: Run 100 Commerce Playbooks",
    description = "Browse or search 100 executable Rex x iCommerce workflows across Orders, Returns, AP, AR, GL, Inventory, Manufacturing, Catalog, EDI, and Governance",
    category = "StateSet",
    keywords = "playbooks 100 workflows recipes orders returns ap ar gl inventory manufacturing catalog edi governance",
    args = { id = "string?", category = "string?" },
    run = function(ctx, args)
      local chosen_id = args and args.id
      if not chosen_id then
        local cat = args and args.category
        if not cat then
          cat = rex.ui.pick{
            title = "StateSet 100 Commerce Playbooks — Choose Domain",
            placeholder = "Pick a category or browse all 100...",
            items = {
              { id = "all", title = "All 100 Playbooks", subtitle = "Search across every Rex x iCommerce workflow", detail = "100", icon = "star" },
              { id = "orders", title = "1. Orders & Fulfillment Ops", subtitle = "Click-to-ship, split shipments, backorders, waves, fraud", detail = "1-10", icon = "package" },
              { id = "returns", title = "2. Returns, Refunds & Post-Purchase", subtitle = "RMAs, restock, store credit, warranties, chargebacks", detail = "11-20", icon = "tag" },
              { id = "ap", title = "3. Accounts Payable & Procurement", subtitle = "3-way match, bills, payment runs, bank clear, POs", detail = "21-30", icon = "document" },
              { id = "ar", title = "4. Accounts Receivable & Credit", subtitle = "AR aging, dunning, write-offs, credit memos & holds", detail = "31-40", icon = "person" },
              { id = "gl", title = "5. General Ledger, Costing & Close", subtitle = "Trial balance, close, cost layers, variances, assets", detail = "41-50", icon = "database" },
              { id = "inventory", title = "6. Inventory, Warehouse & Traceability", subtitle = "Low-stock deficits, bins, cycle counts, transfers, lots, serials", detail = "51-60", icon = "server" },
              { id = "manufacturing", title = "7. Manufacturing, Quality & Supply Chain", subtitle = "BOMs, work orders, batches, QA inspections, NCR holds", detail = "61-70", icon = "gear" },
              { id = "catalog", title = "8. Catalog, Pricing & Storefront", subtitle = "Products, price levels, coupons, carts, gift cards, loyalty", detail = "71-80", icon = "globe" },
              { id = "edi", title = "9. EDI, B2B, Channels & Integrations", subtitle = "X12 850/810/856/997 reconciliation, B2B companies, purgatory", detail = "81-90", icon = "folder" },
              { id = "governance", title = "10. Trust Kernel, Governance, Swarms & A2A", subtitle = "Approvals, outbox DLQ, audit forensics, swarms, x402/A2A", detail = "91-100", icon = "star" },
            },
          }
        end
        if not cat then return end

        local list_sub = { "playbooks", "list" }
        if cat ~= "all" then
          table.insert(list_sub, "--category")
          table.insert(list_sub, cat)
        end
        local listed, lerr = exec_json(cfg, list_sub)
        if not listed or not listed.playbooks then
          rex.log("error", "Could not load playbooks: " .. tostring(lerr))
          return
        end

        local items = {}
        for _, pb in ipairs(listed.playbooks) do
          table.insert(items, {
            id = pb.id,
            title = "#" .. tostring(pb.number) .. " " .. tostring(pb.title),
            subtitle = tostring(pb.summary),
            detail = pb.requiresApply and "write" or "read",
            icon = pb.icon or "star",
          })
        end

        chosen_id = rex.ui.pick{
          title = "Select Playbook (" .. tostring(#items) .. ")",
          placeholder = "Filter by keyword, tool, or dataset...",
          items = items,
        }
      end
      if not chosen_id then return end

      local run_sub = { "playbooks", "run", chosen_id }
      if ctx.session_id then
        table.insert(run_sub, "--session")
        table.insert(run_sub, ctx.session_id)
      end
      if ctx.block_id then
        table.insert(run_sub, "--block")
        table.insert(run_sub, ctx.block_id)
      end
      if ctx.session_id then
        table.insert(run_sub, "--apply")
      end

      local outcome, rerr = exec_json(cfg, run_sub)
      if not outcome then
        rex.log("error", "Playbook run failed: " .. tostring(rerr))
        return
      end

      if outcome.prompt and ctx.block_id then
        pcall(rex.block.call, "com.superlogical.terminal", "input", {
          session_id = ctx.session_id,
          block_id = ctx.block_id,
          parts = { { paste = outcome.prompt } },
        })
      end
      rex.log("info", "Launched Rex Playbook #" .. tostring(outcome.playbook and outcome.playbook.number or chosen_id) .. " (" .. tostring(chosen_id) .. ")")
    end,
  }

  if cfg.bind_keys and rex.bind then
    rex.bind("ctrl+g > w", "stateset_workspace")
    rex.bind("ctrl+g > d", "stateset_open_data")
    rex.bind("ctrl+g > f", "stateset_browse_store")
    rex.bind("ctrl+g > c", "stateset_send_selection")
    rex.bind("ctrl+g > a", "stateset_approvals")
    rex.bind("ctrl+g > o", "stateset_outbox")
    rex.bind("ctrl+g > t", "stateset_attention")
    rex.bind("ctrl+g > s", "stateset_agent_split")
    rex.bind("ctrl+g > v", "stateset_audit_verify")
    rex.bind("ctrl+g > b", "stateset_open_finance")
    rex.bind("ctrl+g > e", "stateset_explain_selected")
    rex.bind("ctrl+g > m", "stateset_swarm")
    rex.bind("ctrl+g > x", "stateset_switch_store")
    rex.bind("ctrl+g > p", "stateset_toggle_apply")
    rex.bind("ctrl+g > k", "stateset_playbooks")
  end

  rex.log("info", "StateSet iCommerce Rex module loaded (db=" .. tostring(cfg.db) .. ")")
  return cfg
end

return M
`;
}

/**
 * Generate the long-running Rex event-watcher script (`watch-commerce.lua`)
 * runnable with `rex do ~/.config/rex/watch-commerce.lua`.
 *
 * Subscribes to `terminal.program_status_changed` and `block_creators_changed`
 * across the session, dynamically updating StateSet block labels when approvals
 * or outbox DLQ alerts transition in/out of `blocked` or `error` states.
 *
 * @returns {string}
 */
export function generateWatchCommerceLuaScript() {
  return `-- StateSet iCommerce live Rex event watcher
-- Run in any Rex session:
--   rex do ~/.config/rex/watch-commerce.lua
--
-- Watches OSC 7501 status updates emitted by stateset-server, stateset-chat,
-- stateset-mcp-http, and stateset-rex watch, updates block labels in real time,
-- and tracks non-terminal block plugin changes.

local BASE_LABELS = {
  ["stateset-server"] = "iCommerce Server",
  ["stateset-chat"] = "Agent Chat",
  ["stateset-mcp-http"] = "MCP HTTP Server",
  ["stateset-rex"] = "Governance Watch",
  ["stateset"] = "StateSet",
}

local function is_stateset_app(app)
  if type(app) ~= "string" then return false end
  return app == "stateset" or string.sub(app, 1, 9) == "stateset-"
end

local function base_label_for(app)
  return BASE_LABELS[app] or ("StateSet (" .. tostring(app) .. ")")
end

local function summarize_records(records)
  local app_name = nil
  local blocked_count = 0
  local error_count = 0
  local working_count = 0

  for _, rec in ipairs(records or {}) do
    if is_stateset_app(rec.app) then
      app_name = app_name or rec.app
      if rec.state == "blocked" then
        blocked_count = blocked_count + 1
      elseif rec.state == "error" then
        error_count = error_count + 1
      elseif rec.state == "working" then
        working_count = working_count + 1
      end
    end
  end

  return app_name, blocked_count, error_count, working_count
end

rex.on("terminal.program_status_changed", function(ctx, ev)
  if not ctx.block_id or not ctx.session_id then return end
  local records = ev.records
  if not records then
    local ok, res = pcall(rex.block.call, "com.superlogical.terminal", "program_status", {
      session_id = ctx.session_id,
      block_id = ctx.block_id,
    })
    if ok and res and res.records then
      records = res.records
    end
  end

  local app_name, blocked_count, error_count, working_count = summarize_records(records)
  if not app_name then return end

  local base = base_label_for(app_name)
  local label = base
  if blocked_count > 0 then
    label = "[APPROVAL x" .. tostring(blocked_count) .. "] " .. base
    rex.log("warn", "StateSet block " .. ctx.block_id .. " needs approval (" .. tostring(blocked_count) .. " pending)")
  elseif error_count > 0 then
    label = "[ALERT x" .. tostring(error_count) .. "] " .. base
    rex.log("error", "StateSet block " .. ctx.block_id .. " reported " .. tostring(error_count) .. " error(s)")
  elseif working_count > 0 then
    label = "[ACTIVE] " .. base
  end

  pcall(rex.session.set_block_label, {
    session_id = ctx.session_id,
    block_id = ctx.block_id,
    label = label,
  })
end)

rex.on("block_creators_changed", function(ctx, ev)
  rex.log("info", "Rex block creators updated (generation=" .. tostring(ev and ev.generation or "?") .. ") — non-terminal StateSet views ready")
end)

rex.log("info", "StateSet iCommerce Rex event watcher active (listening for OSC 7501 status & block creator updates)")
`;
}

/**
 * Generate the 4-line `init.lua` snippet users add to `~/.config/rex/init.lua`.
 *
 * @param {{ dbPath?: string, operator?: string, serverUrl?: string | null }} [options]
 * @returns {string}
 */
export function generateInitLuaSnippet({
  dbPath = './store.db',
  operator = 'operator:rex',
  serverUrl = 'http://127.0.0.1:3847',
} = {}) {
  const absDb = path.resolve(dbPath);
  return [
    '-- StateSet iCommerce Rex Blocks integration',
    'require("stateset").setup({',
    `  db = ${luaString(absDb)},`,
    `  operator = ${luaString(operator)},`,
    `  server_url = ${luaString(serverUrl)},`,
    '  -- trust_resume = true, -- auto-resume StateSet blocks via OSC 7577',
    '  -- bind_keys = true,    -- enable ctrl+g > w/d/f/c/a/o/t/s shortcuts',
    '})',
  ].join('\n');
}
