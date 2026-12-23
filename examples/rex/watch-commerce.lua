-- StateSet iCommerce live Rex event watcher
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
