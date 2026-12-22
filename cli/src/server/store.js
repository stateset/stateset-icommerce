/**
 * Persistent SQLite State Store for StateSet iCommerce Server.
 *
 * Stores server identity, paired principals/devices, one-time pairing codes,
 * shared chat threads & messages, autonomous loops, approval escalations,
 * schedules & runs, org MCP configuration, push tokens, and server events.
 */

import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { openSqliteDatabase } from './sqlite.js';
import {
  DEFAULT_STOREFRONT_CONFIG,
  currencyMinorDecimals,
  formatScaledDecimal,
  normalizeStorefrontConfigPatch,
  parseDecimalToScaled,
  validateSafeMediaUrl,
} from './storefront.js';
import { computePosShiftZReport } from './pos-shifts.js';
import { DEFAULT_EMAIL_CONFIG, normalizeEmailConfigPatch } from './email-mailer.js';
import { normalizeShippingZone, normalizeTaxRule } from './shipping-tax.js';
import {
  generatePairingCode,
  generatePrincipalToken,
  hashSecret,
  normalizePairingCode,
  normalizeRole,
  tokenPrefix,
} from './auth.js';

export const DEFAULT_SERVER_STATE_DIR = path.join(
  os.homedir(),
  '.local',
  'share',
  'stateset',
  'server',
);

export const DEFAULT_OPERATOR_POLICY = Object.freeze({
  maintenanceMode: false,
  maxSingleRefundAmount: null,
  maxStoreCreditAmount: null,
  maxGiftCardAmount: null,
  updatedAt: null,
  updatedBy: null,
});

const DECIMAL_PATTERN = /^([+-]?)(\d+)(?:\.(\d+))?$/;
const POSITIVE_CAP_PATTERN = /^\d+(?:\.\d{1,4})?$/;

/**
 * Exact non-float comparison of two base-10 decimal strings using BigInt scaling.
 * Returns -1 if a < b, 0 if a === b, 1 if a > b.
 */
export function compareDecimalStrings(a, b) {
  const ma = DECIMAL_PATTERN.exec(String(a ?? '').trim());
  const mb = DECIMAL_PATTERN.exec(String(b ?? '').trim());
  if (!ma || !mb) {
    throw new TypeError(`Invalid decimal value(s): "${a}", "${b}"`);
  }
  const scale = Math.max((ma[3] || '').length, (mb[3] || '').length);
  const toScaledBigInt = (match) => {
    const sign = match[1] === '-' ? -1n : 1n;
    const digits = `${match[2]}${(match[3] || '').padEnd(scale, '0')}`;
    const value = BigInt(digits);
    return value === 0n ? 0n : sign * value;
  };
  const va = toScaledBigInt(ma);
  const vb = toScaledBigInt(mb);
  if (va < vb) return -1;
  if (va > vb) return 1;
  return 0;
}

export function normalizePolicyCapAmount(raw, fieldName = 'cap') {
  if (raw === null || raw === '' || String(raw).trim().toLowerCase() === 'none') {
    return null;
  }
  const str = String(raw).trim();
  if (!POSITIVE_CAP_PATTERN.test(str) || !/[1-9]/.test(str)) {
    throw new Error(`${fieldName} must be a positive decimal amount (e.g. "100.00") or null.`);
  }
  return str;
}

function safeJsonParse(raw, fallback = null) {
  if (typeof raw !== 'string' || !raw) return fallback;
  try {
    return JSON.parse(raw);
  } catch {
    return fallback;
  }
}

function slugifyName(name) {
  return (
    String(name || 'icommerce')
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '')
      .slice(0, 48) || 'icommerce'
  );
}

const SCHEMA_SQL = `
CREATE TABLE IF NOT EXISTS server_meta (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS principals (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  role TEXT NOT NULL DEFAULT 'operator',
  scopes_json TEXT NOT NULL DEFAULT '[]',
  token_hash TEXT UNIQUE NOT NULL,
  token_prefix TEXT NOT NULL,
  client_type TEXT NOT NULL DEFAULT 'mobile',
  device_label TEXT,
  tailscale_login TEXT,
  created_at TEXT NOT NULL,
  last_seen_at TEXT,
  revoked_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_principals_token_hash ON principals(token_hash);

CREATE TABLE IF NOT EXISTS pairing_codes (
  id TEXT PRIMARY KEY,
  code_hash TEXT UNIQUE NOT NULL,
  label TEXT NOT NULL,
  role TEXT NOT NULL DEFAULT 'operator',
  scopes_json TEXT NOT NULL DEFAULT '[]',
  expires_at TEXT NOT NULL,
  consumed_at TEXT,
  consumed_by_principal_id TEXT,
  created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_pairing_codes_hash ON pairing_codes(code_hash);

CREATE TABLE IF NOT EXISTS chat_sessions (
  chat_id TEXT PRIMARY KEY,
  principal_id TEXT,
  name TEXT,
  status TEXT NOT NULL DEFAULT 'idle',
  agent_session_id TEXT,
  agent_name TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_chat_sessions_updated ON chat_sessions(updated_at DESC);

CREATE TABLE IF NOT EXISTS chat_messages (
  id TEXT PRIMARY KEY,
  chat_id TEXT NOT NULL,
  role TEXT NOT NULL,
  body TEXT NOT NULL,
  from_agent INTEGER NOT NULL DEFAULT 0,
  tool_calls_json TEXT,
  metadata_json TEXT,
  created_at TEXT NOT NULL,
  FOREIGN KEY (chat_id) REFERENCES chat_sessions(chat_id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_chat_messages_chat ON chat_messages(chat_id, created_at ASC);

CREATE TABLE IF NOT EXISTS autonomous_loops (
  loop_id TEXT PRIMARY KEY,
  chat_id TEXT,
  idempotency_key TEXT UNIQUE,
  task TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'running',
  current_iteration INTEGER NOT NULL DEFAULT 0,
  max_iterations INTEGER NOT NULL DEFAULT 20,
  budget_cents INTEGER,
  total_tokens INTEGER NOT NULL DEFAULT 0,
  total_cost_cents INTEGER NOT NULL DEFAULT 0,
  total_errors INTEGER NOT NULL DEFAULT 0,
  last_checkpoint_id TEXT,
  started_at TEXT,
  paused_at TEXT,
  completed_at TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  last_activity_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_loops_updated ON autonomous_loops(updated_at DESC);

CREATE TABLE IF NOT EXISTS loop_iterations (
  id TEXT PRIMARY KEY,
  loop_id TEXT NOT NULL,
  iteration_number INTEGER NOT NULL,
  context_summary TEXT,
  prompt_tokens INTEGER NOT NULL DEFAULT 0,
  completion_tokens INTEGER NOT NULL DEFAULT 0,
  duration_ms INTEGER NOT NULL DEFAULT 0,
  errors_json TEXT NOT NULL DEFAULT '[]',
  retry_count INTEGER NOT NULL DEFAULT 0,
  completion_detected INTEGER NOT NULL DEFAULT 0,
  completion_phrase TEXT,
  created_at TEXT NOT NULL,
  FOREIGN KEY (loop_id) REFERENCES autonomous_loops(loop_id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_loop_iterations_loop ON loop_iterations(loop_id, iteration_number ASC);

CREATE TABLE IF NOT EXISTS loop_checkpoints (
  id TEXT PRIMARY KEY,
  loop_id TEXT NOT NULL,
  iteration INTEGER NOT NULL,
  type TEXT NOT NULL DEFAULT 'iteration',
  reason TEXT,
  created_at TEXT NOT NULL,
  FOREIGN KEY (loop_id) REFERENCES autonomous_loops(loop_id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_loop_checkpoints_loop ON loop_checkpoints(loop_id, created_at DESC);

CREATE TABLE IF NOT EXISTS escalations (
  id TEXT PRIMARY KEY,
  loop_id TEXT NOT NULL,
  chat_id TEXT,
  approval_request_id TEXT,
  iteration INTEGER,
  type TEXT NOT NULL DEFAULT 'tool_approval',
  severity TEXT NOT NULL DEFAULT 'medium',
  title TEXT NOT NULL,
  description TEXT,
  error_details TEXT,
  suggested_actions_json TEXT NOT NULL DEFAULT '["approve","deny"]',
  status TEXT NOT NULL DEFAULT 'pending',
  resolution TEXT,
  modified_approach TEXT,
  resolved_by TEXT,
  resolved_at TEXT,
  tool_call_id TEXT,
  tool_name TEXT,
  tool_input_json TEXT,
  timeout_at TEXT,
  created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_escalations_status_created ON escalations(status, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_escalations_loop ON escalations(loop_id, created_at DESC);

CREATE TABLE IF NOT EXISTS schedules (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  task TEXT NOT NULL,
  interval_minutes INTEGER NOT NULL DEFAULT 60,
  timezone TEXT NOT NULL DEFAULT 'UTC',
  is_active INTEGER NOT NULL DEFAULT 1,
  budget_cents INTEGER,
  next_run_at TEXT,
  last_run_at TEXT,
  last_run_status TEXT,
  total_runs INTEGER NOT NULL DEFAULT 0,
  success_runs INTEGER NOT NULL DEFAULT 0,
  failure_runs INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS schedule_runs (
  id TEXT PRIMARY KEY,
  schedule_id TEXT NOT NULL,
  trigger TEXT NOT NULL DEFAULT 'scheduled',
  status TEXT NOT NULL DEFAULT 'completed',
  session_id TEXT,
  cost_estimate_cents INTEGER DEFAULT 0,
  result_summary TEXT,
  error TEXT,
  started_at TEXT NOT NULL,
  completed_at TEXT,
  FOREIGN KEY (schedule_id) REFERENCES schedules(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_schedule_runs_schedule ON schedule_runs(schedule_id, started_at DESC);

CREATE TABLE IF NOT EXISTS mcp_config (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  enabled_servers_json TEXT,
  enabled_tools_json TEXT,
  enabled_base_tools_json TEXT,
  persona TEXT,
  updated_by TEXT,
  updated_at TEXT
);

CREATE TABLE IF NOT EXISTS message_feedback (
  id TEXT PRIMARY KEY,
  chat_id TEXT,
  message_id TEXT NOT NULL,
  principal_id TEXT,
  rating TEXT NOT NULL,
  comment TEXT,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS push_registrations (
  token TEXT PRIMARY KEY,
  principal_id TEXT NOT NULL,
  platform TEXT,
  device_label TEXT,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS server_events (
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  type TEXT NOT NULL,
  session_id TEXT,
  payload_json TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_server_events_session ON server_events(session_id, seq);

CREATE TABLE IF NOT EXISTS webhook_sources (
  source TEXT PRIMARY KEY,
  secret TEXT NOT NULL,
  description TEXT,
  auto_task TEXT,
  reconcile INTEGER NOT NULL DEFAULT 0,
  enabled INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS webhook_events (
  id TEXT PRIMARY KEY,
  source TEXT NOT NULL,
  event_type TEXT NOT NULL,
  external_event_id TEXT,
  verified INTEGER NOT NULL DEFAULT 1,
  payload_json TEXT NOT NULL,
  reconciliation_json TEXT,
  received_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_webhook_events_received ON webhook_events(received_at DESC);
CREATE UNIQUE INDEX IF NOT EXISTS idx_webhook_events_source_ext_id
  ON webhook_events(source, external_event_id)
  WHERE external_event_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS outbound_webhooks (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  url TEXT NOT NULL,
  secret TEXT NOT NULL,
  events_json TEXT NOT NULL,
  enabled INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS outbound_webhook_deliveries (
  id TEXT PRIMARY KEY,
  webhook_id TEXT NOT NULL,
  event_type TEXT NOT NULL,
  status_code INTEGER,
  ok INTEGER NOT NULL DEFAULT 0,
  duration_ms INTEGER NOT NULL DEFAULT 0,
  error TEXT,
  payload_json TEXT,
  delivered_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_outbound_deliveries_time ON outbound_webhook_deliveries(delivered_at DESC);

CREATE TABLE IF NOT EXISTS storefront_idempotency (
  idempotency_key TEXT PRIMARY KEY,
  request_hash TEXT NOT NULL,
  status_code INTEGER NOT NULL,
  response_json TEXT NOT NULL,
  created_at TEXT NOT NULL,
  expires_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_storefront_idem_expires ON storefront_idempotency(expires_at);

CREATE TABLE IF NOT EXISTS storefront_product_media (
  sku TEXT PRIMARY KEY,
  image_url TEXT NOT NULL,
  alt_text TEXT,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS server_email_deliveries (
  id TEXT PRIMARY KEY,
  provider TEXT NOT NULL,
  template TEXT NOT NULL,
  to_email TEXT NOT NULL,
  subject TEXT NOT NULL,
  status TEXT NOT NULL,
  status_code INTEGER,
  provider_message_id TEXT,
  error TEXT,
  duration_ms INTEGER NOT NULL DEFAULT 0,
  text_preview TEXT,
  html_body TEXT,
  metadata_json TEXT,
  sent_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_email_deliveries_sent ON server_email_deliveries(sent_at DESC);

CREATE TABLE IF NOT EXISTS storefront_cart_recovery_log (
  id TEXT PRIMARY KEY,
  cart_id TEXT NOT NULL,
  email TEXT NOT NULL,
  delivery_id TEXT,
  sent_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_cart_recovery_cart ON storefront_cart_recovery_log(cart_id, sent_at DESC);

CREATE TABLE IF NOT EXISTS storefront_shipping_zones (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  countries_json TEXT NOT NULL,
  methods_json TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS storefront_tax_rules (
  id TEXT PRIMARY KEY,
  country_code TEXT NOT NULL,
  region_code TEXT,
  rate_bps INTEGER NOT NULL,
  label TEXT NOT NULL,
  tax_shipping INTEGER NOT NULL DEFAULT 0,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS storefront_customer_codes (
  email TEXT PRIMARY KEY,
  code_hash TEXT NOT NULL,
  attempts INTEGER NOT NULL DEFAULT 0,
  expires_at INTEGER NOT NULL,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS storefront_customer_sessions (
  token_hash TEXT PRIMARY KEY,
  email TEXT NOT NULL,
  created_at TEXT NOT NULL,
  expires_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_sf_cust_sessions_expires ON storefront_customer_sessions(expires_at);

CREATE TABLE IF NOT EXISTS storefront_stock_alerts (
  id TEXT PRIMARY KEY,
  sku TEXT NOT NULL,
  email TEXT NOT NULL,
  product_name TEXT,
  status TEXT NOT NULL DEFAULT 'waiting',
  notified_at TEXT,
  created_at TEXT NOT NULL,
  UNIQUE(sku, email)
);

CREATE INDEX IF NOT EXISTS idx_sf_stock_alerts_sku_status ON storefront_stock_alerts(sku, status);

CREATE TABLE IF NOT EXISTS storefront_payment_links (
  id TEXT PRIMARY KEY,
  slug TEXT NOT NULL UNIQUE,
  title TEXT NOT NULL,
  description TEXT,
  items_json TEXT NOT NULL,
  coupon_code TEXT,
  active INTEGER NOT NULL DEFAULT 1,
  views_count INTEGER NOT NULL DEFAULT 0,
  max_uses INTEGER,
  uses_count INTEGER NOT NULL DEFAULT 0,
  expires_at TEXT,
  created_by TEXT,
  created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_sf_pay_links_slug ON storefront_payment_links(slug);

CREATE TABLE IF NOT EXISTS storefront_product_categories (
  sku TEXT PRIMARY KEY,
  category TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS pos_shifts (
  id TEXT PRIMARY KEY,
  register_id TEXT NOT NULL,
  cashier TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'open',
  currency TEXT NOT NULL DEFAULT 'USD',
  opening_float TEXT NOT NULL DEFAULT '0.00',
  expected_cash TEXT,
  counted_cash TEXT,
  cash_variance TEXT,
  z_report_json TEXT,
  z_report_digest TEXT,
  notes TEXT,
  opened_at TEXT NOT NULL,
  closed_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_pos_shifts_register_status ON pos_shifts(register_id, status, opened_at DESC);

CREATE TABLE IF NOT EXISTS pos_shift_events (
  id TEXT PRIMARY KEY,
  shift_id TEXT NOT NULL,
  type TEXT NOT NULL,
  order_id TEXT,
  order_number TEXT,
  payment_method TEXT,
  amount TEXT NOT NULL DEFAULT '0.00',
  tax_amount TEXT NOT NULL DEFAULT '0.00',
  cash_delta TEXT NOT NULL DEFAULT '0.00',
  note TEXT,
  actor TEXT,
  created_at TEXT NOT NULL,
  FOREIGN KEY (shift_id) REFERENCES pos_shifts(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_pos_shift_events_shift ON pos_shift_events(shift_id, created_at ASC);

CREATE TABLE IF NOT EXISTS pos_refunds (
  id TEXT PRIMARY KEY,
  order_id TEXT NOT NULL,
  order_number TEXT NOT NULL,
  shift_id TEXT,
  register_id TEXT,
  refund_method TEXT NOT NULL DEFAULT 'cash',
  currency TEXT NOT NULL DEFAULT 'USD',
  amount TEXT NOT NULL,
  restocked INTEGER NOT NULL DEFAULT 1,
  items_json TEXT NOT NULL DEFAULT '[]',
  reason TEXT,
  cashier TEXT,
  refund_digest TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_pos_refunds_order ON pos_refunds(order_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_pos_refunds_shift ON pos_refunds(shift_id, created_at DESC);

CREATE TABLE IF NOT EXISTS storefront_pickups (
  id TEXT PRIMARY KEY,
  order_id TEXT NOT NULL UNIQUE,
  order_number TEXT NOT NULL,
  pickup_code TEXT NOT NULL,
  customer_email TEXT NOT NULL,
  customer_name TEXT,
  location_note TEXT,
  status TEXT NOT NULL DEFAULT 'ready',
  ready_at TEXT NOT NULL,
  picked_up_at TEXT,
  picked_up_by TEXT
);

CREATE INDEX IF NOT EXISTS idx_sf_pickups_status ON storefront_pickups(status, ready_at DESC);
CREATE INDEX IF NOT EXISTS idx_sf_pickups_order_num ON storefront_pickups(order_number);

CREATE TABLE IF NOT EXISTS store_locations (
  id TEXT PRIMARY KEY,
  code TEXT NOT NULL UNIQUE,
  name TEXT NOT NULL,
  type TEXT NOT NULL DEFAULT 'retail',
  address TEXT,
  country_code TEXT,
  currency TEXT NOT NULL DEFAULT 'USD',
  pickup_enabled INTEGER NOT NULL DEFAULT 1,
  active INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS location_inventory (
  location_id TEXT NOT NULL,
  sku TEXT NOT NULL,
  quantity INTEGER NOT NULL DEFAULT 0,
  reorder_point INTEGER NOT NULL DEFAULT 0,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (location_id, sku),
  FOREIGN KEY (location_id) REFERENCES store_locations(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS stock_transfers (
  id TEXT PRIMARY KEY,
  from_location_id TEXT NOT NULL,
  to_location_id TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'in_transit',
  items_json TEXT NOT NULL,
  reference_note TEXT,
  created_by TEXT,
  received_by TEXT,
  created_at TEXT NOT NULL,
  received_at TEXT,
  FOREIGN KEY (from_location_id) REFERENCES store_locations(id),
  FOREIGN KEY (to_location_id) REFERENCES store_locations(id)
);

CREATE INDEX IF NOT EXISTS idx_stock_transfers_status ON stock_transfers(status, created_at DESC);

CREATE TABLE IF NOT EXISTS b2b_price_tiers (
  id TEXT PRIMARY KEY,
  sku TEXT,
  min_qty INTEGER NOT NULL,
  discount_bps INTEGER NOT NULL,
  label TEXT,
  created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_b2b_price_tiers_sku_qty ON b2b_price_tiers(sku, min_qty ASC);

CREATE TABLE IF NOT EXISTS b2b_quotes (
  id TEXT PRIMARY KEY,
  quote_number TEXT NOT NULL UNIQUE,
  company_name TEXT NOT NULL,
  contact_email TEXT NOT NULL,
  buyer_tax_id TEXT,
  buyer_country TEXT,
  po_number TEXT,
  payment_terms TEXT NOT NULL DEFAULT 'net_30',
  due_date TEXT,
  currency TEXT NOT NULL DEFAULT 'USD',
  status TEXT NOT NULL DEFAULT 'pending',
  subtotal TEXT NOT NULL,
  volume_discount TEXT NOT NULL DEFAULT '0.00',
  tax_amount TEXT NOT NULL DEFAULT '0.00',
  total TEXT NOT NULL,
  reverse_charge_applied INTEGER NOT NULL DEFAULT 0,
  items_json TEXT NOT NULL,
  quote_digest TEXT NOT NULL,
  converted_order_id TEXT,
  converted_order_number TEXT,
  notes TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_b2b_quotes_status ON b2b_quotes(status, created_at DESC);
`;

export class ServerStateStore {
  /**
   * @param {{ dbPath?: string, serverName?: string }} [options]
   */
  constructor({ dbPath = ':memory:', serverName = null } = {}) {
    this.dbPath = dbPath;
    this.db = openSqliteDatabase(dbPath);
    this.db.exec(SCHEMA_SQL);
    this._runMigrations();
    this._ensureServerMeta(serverName);
  }

  _runMigrations() {
    const cols = this.db.prepare('PRAGMA table_info(webhook_sources)').all();
    if (!cols.some((c) => c.name === 'auto_task')) {
      this.db.exec('ALTER TABLE webhook_sources ADD COLUMN auto_task TEXT');
    }
    if (cols.length > 0 && !cols.some((c) => c.name === 'reconcile')) {
      this.db.exec('ALTER TABLE webhook_sources ADD COLUMN reconcile INTEGER NOT NULL DEFAULT 0');
    }
    const whevCols = this.db.prepare('PRAGMA table_info(webhook_events)').all();
    if (whevCols.length > 0 && !whevCols.some((c) => c.name === 'external_event_id')) {
      this.db.exec('ALTER TABLE webhook_events ADD COLUMN external_event_id TEXT');
    }
    if (whevCols.length > 0 && !whevCols.some((c) => c.name === 'reconciliation_json')) {
      this.db.exec('ALTER TABLE webhook_events ADD COLUMN reconciliation_json TEXT');
    }
    this.db.exec(
      `CREATE UNIQUE INDEX IF NOT EXISTS idx_webhook_events_source_ext_id
       ON webhook_events(source, external_event_id)
       WHERE external_event_id IS NOT NULL`,
    );
    const dlvCols = this.db.prepare('PRAGMA table_info(outbound_webhook_deliveries)').all();
    if (dlvCols.length > 0 && !dlvCols.some((c) => c.name === 'payload_json')) {
      this.db.exec('ALTER TABLE outbound_webhook_deliveries ADD COLUMN payload_json TEXT');
    }
  }

  _ensureServerMeta(requestedName) {
    const now = new Date().toISOString();
    const existingId = this.getMeta('server_id');
    if (!existingId) {
      this.setMeta('server_id', `icommerce-${crypto.randomBytes(6).toString('hex')}`);
      this.setMeta('created_at', now);
    }
    const existingName = this.getMeta('server_name');
    if (requestedName && String(requestedName).trim()) {
      this.setMeta('server_name', String(requestedName).trim());
    } else if (!existingName) {
      this.setMeta('server_name', `${os.hostname()} iCommerce`);
    }
  }

  getMeta(key) {
    const row = this.db.prepare('SELECT value FROM server_meta WHERE key = ?').get(key);
    return row ? row.value : null;
  }

  setMeta(key, value) {
    this.db
      .prepare(
        `INSERT INTO server_meta (key, value) VALUES (?, ?)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value`,
      )
      .run(key, String(value));
  }

  getServerMeta() {
    const serverId = this.getMeta('server_id') || 'icommerce-local';
    const serverName = this.getMeta('server_name') || 'StateSet iCommerce';
    return {
      serverId,
      serverName,
      serverSlug: slugifyName(serverName),
      createdAt: this.getMeta('created_at'),
    };
  }

  // ============================================================================
  // Principals & Pairing
  // ============================================================================

  createPrincipal({
    name,
    role = 'operator',
    scopes = [],
    clientType = 'mobile',
    deviceLabel = null,
    tailscaleLogin = null,
    token = null,
  }) {
    const id = `prn_${crypto.randomBytes(8).toString('hex')}`;
    const rawToken = token || generatePrincipalToken();
    const now = new Date().toISOString();
    const normalizedRole = normalizeRole(role, 'operator');

    this.db
      .prepare(
        `INSERT INTO principals (
          id, name, role, scopes_json, token_hash, token_prefix,
          client_type, device_label, tailscale_login, created_at, last_seen_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
      )
      .run(
        id,
        String(name || deviceLabel || 'Paired Device').trim(),
        normalizedRole,
        JSON.stringify(Array.isArray(scopes) ? scopes : []),
        hashSecret(rawToken),
        tokenPrefix(rawToken),
        String(clientType || 'mobile'),
        deviceLabel ? String(deviceLabel).trim() : null,
        tailscaleLogin ? String(tailscaleLogin).trim().toLowerCase() : null,
        now,
        now,
      );

    return {
      token: rawToken,
      principal: this.getPrincipalById(id),
    };
  }

  getPrincipalById(id) {
    const row = this.db.prepare('SELECT * FROM principals WHERE id = ?').get(id);
    return row ? this._mapPrincipal(row) : null;
  }

  findPrincipalByToken(rawToken) {
    if (typeof rawToken !== 'string' || !rawToken.trim()) return null;
    const digest = hashSecret(rawToken.trim());
    const row = this.db
      .prepare('SELECT * FROM principals WHERE token_hash = ? AND revoked_at IS NULL')
      .get(digest);
    if (!row) return null;
    this.db
      .prepare('UPDATE principals SET last_seen_at = ? WHERE id = ?')
      .run(new Date().toISOString(), row.id);
    return this._mapPrincipal(row);
  }

  ensureTailscalePrincipal({ login, displayName, defaultRole = 'admin' }) {
    const normalizedLogin = String(login).trim().toLowerCase();
    const existing = this.db
      .prepare('SELECT * FROM principals WHERE tailscale_login = ? AND revoked_at IS NULL')
      .get(normalizedLogin);
    if (existing) {
      this.db
        .prepare('UPDATE principals SET last_seen_at = ? WHERE id = ?')
        .run(new Date().toISOString(), existing.id);
      return this._mapPrincipal(existing);
    }
    const { principal } = this.createPrincipal({
      name: displayName || normalizedLogin,
      role: defaultRole,
      clientType: 'tailscale',
      deviceLabel: `Tailscale (${normalizedLogin})`,
      tailscaleLogin: normalizedLogin,
    });
    return principal;
  }

  listPrincipals({ includeRevoked = false } = {}) {
    const rows = includeRevoked
      ? this.db.prepare('SELECT * FROM principals ORDER BY created_at DESC').all()
      : this.db
          .prepare('SELECT * FROM principals WHERE revoked_at IS NULL ORDER BY created_at DESC')
          .all();
    return rows.map((row) => this._mapPrincipal(row));
  }

  revokePrincipal(id) {
    const now = new Date().toISOString();
    const res = this.db
      .prepare('UPDATE principals SET revoked_at = ? WHERE id = ? AND revoked_at IS NULL')
      .run(now, id);
    return res.changes > 0;
  }

  rotatePrincipalToken(id) {
    const newToken = generatePrincipalToken();
    const res = this.db
      .prepare(
        `UPDATE principals
         SET token_hash = ?, token_prefix = ?
         WHERE id = ? AND revoked_at IS NULL`,
      )
      .run(hashSecret(newToken), tokenPrefix(newToken), id);
    if (res.changes === 0) return null;
    return {
      token: newToken,
      principal: this.getPrincipalById(id),
    };
  }

  countActivePrincipals() {
    const row = this.db
      .prepare('SELECT COUNT(*) AS count FROM principals WHERE revoked_at IS NULL')
      .get();
    return Number(row?.count ?? 0);
  }

  _mapPrincipal(row) {
    return {
      id: row.id,
      name: row.name,
      role: row.role,
      scopes: safeJsonParse(row.scopes_json, []),
      tokenPrefix: row.token_prefix,
      clientType: row.client_type,
      deviceLabel: row.device_label,
      tailscaleLogin: row.tailscale_login,
      createdAt: row.created_at,
      lastSeenAt: row.last_seen_at,
      revokedAt: row.revoked_at,
    };
  }

  createPairingCode({
    label = 'iPhone Console',
    role = 'admin',
    scopes = [],
    ttlSeconds = 600,
  } = {}) {
    const id = `pair_${crypto.randomBytes(6).toString('hex')}`;
    const code = generatePairingCode();
    const now = Date.now();
    const createdAt = new Date(now).toISOString();
    const clampedTtl = Math.max(30, Math.min(Number(ttlSeconds) || 600, 3600));
    const expiresAt = new Date(now + clampedTtl * 1000).toISOString();
    const normalizedRole = normalizeRole(role, 'admin');

    this.db
      .prepare(
        `INSERT INTO pairing_codes (
          id, code_hash, label, role, scopes_json, expires_at, created_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?)`,
      )
      .run(
        id,
        hashSecret(normalizePairingCode(code)),
        String(label || 'Mobile Device').trim(),
        normalizedRole,
        JSON.stringify(Array.isArray(scopes) ? scopes : []),
        expiresAt,
        createdAt,
      );

    return {
      id,
      code,
      label: String(label || 'Mobile Device').trim(),
      role: normalizedRole,
      expiresAt,
      createdAt,
    };
  }

  /**
   * Atomically verify & consume a one-time pairing code and mint a new principal token.
   */
  redeemPairingCode(rawCode, { deviceName = null, clientType = 'ios' } = {}) {
    const normalized = normalizePairingCode(rawCode);
    if (!normalized || normalized.length < 8) {
      return { ok: false, error: 'Invalid pairing code format.' };
    }
    const digest = hashSecret(normalized);

    return this.db.transaction(() => {
      const row = this.db.prepare('SELECT * FROM pairing_codes WHERE code_hash = ?').get(digest);
      if (!row) {
        return { ok: false, error: 'Pairing code not found.' };
      }
      if (row.consumed_at) {
        return { ok: false, error: 'Pairing code has already been used.' };
      }
      const nowIso = new Date().toISOString();
      if (Date.parse(row.expires_at) <= Date.now()) {
        return { ok: false, error: 'Pairing code has expired.' };
      }

      const label = (deviceName && String(deviceName).trim()) || row.label;
      const { token, principal } = this.createPrincipal({
        name: label,
        role: row.role,
        scopes: safeJsonParse(row.scopes_json, []),
        clientType: clientType || 'ios',
        deviceLabel: label,
      });

      this.db
        .prepare(
          'UPDATE pairing_codes SET consumed_at = ?, consumed_by_principal_id = ? WHERE id = ?',
        )
        .run(nowIso, principal.id, row.id);

      return { ok: true, token, principal };
    });
  }

  // ============================================================================
  // Chat Sessions & Messages
  // ============================================================================

  ensureChatSession(chatId, { principalId = null, name = null, status = 'idle' } = {}) {
    const id = String(chatId || crypto.randomUUID()).trim();
    const existing = this.getChatSession(id);
    if (existing) return existing;

    const now = new Date().toISOString();
    this.db
      .prepare(
        `INSERT INTO chat_sessions (chat_id, principal_id, name, status, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?)`,
      )
      .run(id, principalId, name || 'New conversation', status, now, now);
    return this.getChatSession(id);
  }

  getChatSession(chatId) {
    const row = this.db.prepare('SELECT * FROM chat_sessions WHERE chat_id = ?').get(chatId);
    if (!row) return null;
    return {
      chat_id: row.chat_id,
      id: row.chat_id,
      name: row.name,
      status: row.status,
      session_id: row.agent_session_id,
      agent_name: row.agent_name,
      principal_id: row.principal_id,
      created_at: row.created_at,
      updated_at: row.updated_at,
    };
  }

  updateChatSession(chatId, updates = {}) {
    const current = this.getChatSession(chatId);
    if (!current) return null;
    const now = new Date().toISOString();
    this.db
      .prepare(
        `UPDATE chat_sessions
         SET name = ?, status = ?, agent_session_id = ?, agent_name = ?, updated_at = ?
         WHERE chat_id = ?`,
      )
      .run(
        updates.name !== undefined ? updates.name : current.name,
        updates.status !== undefined ? updates.status : current.status,
        updates.session_id !== undefined ? updates.session_id : current.session_id,
        updates.agent_name !== undefined ? updates.agent_name : current.agent_name,
        now,
        chatId,
      );
    return this.getChatSession(chatId);
  }

  listChatSessions({ limit = 30, offset = 0, query = null } = {}) {
    const clampedLimit = Math.max(1, Math.min(Number(limit) || 30, 100));
    const clampedOffset = Math.max(0, Number(offset) || 0);
    let rows;
    if (query && String(query).trim()) {
      const pattern = `%${String(query).trim().toLowerCase()}%`;
      rows = this.db
        .prepare(
          `SELECT * FROM chat_sessions
           WHERE LOWER(COALESCE(name, '')) LIKE ? OR LOWER(chat_id) LIKE ?
           ORDER BY updated_at DESC LIMIT ? OFFSET ?`,
        )
        .all(pattern, pattern, clampedLimit, clampedOffset);
    } else {
      rows = this.db
        .prepare('SELECT * FROM chat_sessions ORDER BY updated_at DESC LIMIT ? OFFSET ?')
        .all(clampedLimit, clampedOffset);
    }
    return rows.map((row) => ({
      chat_id: row.chat_id,
      id: row.chat_id,
      name: row.name,
      status: row.status,
      session_id: row.agent_session_id,
      created_at: row.created_at,
      updated_at: row.updated_at,
    }));
  }

  deleteChatSession(chatId) {
    const res = this.db.prepare('DELETE FROM chat_sessions WHERE chat_id = ?').run(chatId);
    return res.changes > 0;
  }

  appendChatMessage(
    chatId,
    { id = null, role, body, fromAgent = false, toolCalls = null, metadata = null },
  ) {
    this.ensureChatSession(chatId, {
      name:
        role === 'user'
          ? String(body || '')
              .trim()
              .slice(0, 72) || 'Chat session'
          : 'Chat session',
    });
    const msgId = id || `msg_${crypto.randomUUID()}`;
    const now = new Date().toISOString();
    this.db
      .prepare(
        `INSERT INTO chat_messages (
          id, chat_id, role, body, from_agent, tool_calls_json, metadata_json, created_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?)`,
      )
      .run(
        msgId,
        chatId,
        role,
        String(body ?? ''),
        fromAgent ? 1 : 0,
        toolCalls ? JSON.stringify(toolCalls) : null,
        metadata ? JSON.stringify(metadata) : null,
        now,
      );

    // Promote first user prompt into chat title if still default.
    const session = this.getChatSession(chatId);
    const shouldRename =
      role === 'user' &&
      session &&
      (!session.name || session.name === 'New conversation' || session.name === 'Chat session');
    this.updateChatSession(chatId, {
      ...(shouldRename
        ? {
            name:
              String(body || '')
                .trim()
                .slice(0, 72) || 'Chat session',
          }
        : {}),
    });

    return {
      id: msgId,
      chat_id: chatId,
      role,
      body: String(body ?? ''),
      from: fromAgent ? 'agent' : 'user',
      fromAgent: Boolean(fromAgent),
      tool_calls: toolCalls,
      metadata,
      created_at: now,
    };
  }

  listChatMessages(chatId, { limit = 200 } = {}) {
    const clampedLimit = Math.max(1, Math.min(Number(limit) || 200, 500));
    const rows = this.db
      .prepare(`SELECT * FROM chat_messages WHERE chat_id = ? ORDER BY created_at ASC LIMIT ?`)
      .all(chatId, clampedLimit);
    return rows.map((row) => ({
      id: row.id,
      body: row.body,
      from: row.from_agent ? 'agent' : 'user',
      fromAgent: Boolean(row.from_agent),
      role: row.role,
      tool_calls: safeJsonParse(row.tool_calls_json, null),
      metadata: safeJsonParse(row.metadata_json, null),
      created_at: row.created_at,
    }));
  }

  // ============================================================================
  // Autonomous Loops
  // ============================================================================

  createLoop({
    chatId = null,
    task,
    idempotencyKey = null,
    budgetCents = null,
    maxIterations = 20,
  }) {
    if (idempotencyKey) {
      const existing = this.db
        .prepare('SELECT * FROM autonomous_loops WHERE idempotency_key = ?')
        .get(idempotencyKey);
      if (existing) {
        const mapped = this._mapLoop(existing);
        if (mapped.task !== task || (chatId && mapped.chat_id && mapped.chat_id !== chatId)) {
          return { conflict: 'key_reused', loop: mapped };
        }
        if (
          mapped.status === 'failed' ||
          mapped.status === 'cancelled' ||
          mapped.status === 'completed'
        ) {
          return { conflict: 'ended', loop: mapped };
        }
        return { existing: true, loop: mapped };
      }
    }

    const loopId = `loop_${crypto.randomUUID().slice(0, 12)}`;
    const now = new Date().toISOString();
    this.db
      .prepare(
        `INSERT INTO autonomous_loops (
          loop_id, chat_id, idempotency_key, task, status, current_iteration, max_iterations,
          budget_cents, started_at, created_at, updated_at, last_activity_at
        ) VALUES (?, ?, ?, ?, 'running', 0, ?, ?, ?, ?, ?, ?)`,
      )
      .run(
        loopId,
        chatId,
        idempotencyKey || null,
        String(task || 'Autonomous task'),
        Number(maxIterations) || 20,
        Number.isFinite(Number(budgetCents)) ? Number(budgetCents) : null,
        now,
        now,
        now,
        now,
      );
    return { created: true, loop: this.getLoop(loopId) };
  }

  getLoop(loopId) {
    const row = this.db.prepare('SELECT * FROM autonomous_loops WHERE loop_id = ?').get(loopId);
    return row ? this._mapLoop(row) : null;
  }

  updateLoop(loopId, updates = {}) {
    const current = this.getLoop(loopId);
    if (!current) return null;
    const now = new Date().toISOString();
    const nextStatus = updates.status ?? current.status;
    const completedAt =
      updates.completed_at !== undefined
        ? updates.completed_at
        : nextStatus === 'completed' || nextStatus === 'failed' || nextStatus === 'cancelled'
          ? current.completed_at || now
          : current.completed_at;
    this.db
      .prepare(
        `UPDATE autonomous_loops
         SET status = ?, current_iteration = ?, total_tokens = ?, total_cost_cents = ?,
             total_errors = ?, last_checkpoint_id = ?, paused_at = ?, completed_at = ?,
             updated_at = ?, last_activity_at = ?
         WHERE loop_id = ?`,
      )
      .run(
        nextStatus,
        updates.current_iteration ?? current.current_iteration,
        updates.total_tokens ?? current.total_tokens,
        updates.total_cost_cents ?? current.total_cost_cents,
        updates.total_errors ?? current.total_errors,
        updates.last_checkpoint_id !== undefined
          ? updates.last_checkpoint_id
          : current.last_checkpoint_id,
        updates.paused_at !== undefined ? updates.paused_at : current.paused_at,
        completedAt,
        now,
        now,
        loopId,
      );
    return this.getLoop(loopId);
  }

  recordLoopIteration(
    loopId,
    {
      iterationNumber,
      contextSummary = null,
      promptTokens = 0,
      completionTokens = 0,
      durationMs = 0,
      errors = [],
      retryCount = 0,
      completionDetected = false,
      completionPhrase = null,
    },
  ) {
    const id = `iter_${crypto.randomUUID().slice(0, 12)}`;
    const now = new Date().toISOString();
    this.db
      .prepare(
        `INSERT INTO loop_iterations (
          id, loop_id, iteration_number, context_summary, prompt_tokens, completion_tokens,
          duration_ms, errors_json, retry_count, completion_detected, completion_phrase, created_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
      )
      .run(
        id,
        loopId,
        Number(iterationNumber) || 1,
        contextSummary ? String(contextSummary) : null,
        Number(promptTokens) || 0,
        Number(completionTokens) || 0,
        Number(durationMs) || 0,
        JSON.stringify(Array.isArray(errors) ? errors.map(String) : []),
        Number(retryCount) || 0,
        completionDetected ? 1 : 0,
        completionPhrase ? String(completionPhrase) : null,
        now,
      );
    return {
      id,
      loop_id: loopId,
      iteration_number: Number(iterationNumber) || 1,
      context_summary: contextSummary,
      prompt_tokens: Number(promptTokens) || 0,
      completion_tokens: Number(completionTokens) || 0,
      duration_ms: Number(durationMs) || 0,
      errors: Array.isArray(errors) ? errors.map(String) : [],
      retry_count: Number(retryCount) || 0,
      completion_detected: Boolean(completionDetected),
      completion_phrase: completionPhrase,
      created_at: now,
    };
  }

  listLoopIterations(loopId, { limit = 50 } = {}) {
    const clampedLimit = Math.max(1, Math.min(Number(limit) || 50, 200));
    const rows = this.db
      .prepare(
        'SELECT * FROM loop_iterations WHERE loop_id = ? ORDER BY iteration_number ASC LIMIT ?',
      )
      .all(loopId, clampedLimit);
    return rows.map((row) => ({
      id: row.id,
      loop_id: row.loop_id,
      iteration_number: row.iteration_number,
      context_summary: row.context_summary,
      prompt_tokens: row.prompt_tokens,
      completion_tokens: row.completion_tokens,
      duration_ms: row.duration_ms,
      errors: safeJsonParse(row.errors_json, []),
      retry_count: row.retry_count,
      completion_detected: Boolean(row.completion_detected),
      completion_phrase: row.completion_phrase,
      created_at: row.created_at,
    }));
  }

  createLoopCheckpoint(loopId, { iteration = 1, type = 'iteration', reason = null } = {}) {
    const id = `ckpt_${crypto.randomUUID().slice(0, 12)}`;
    const now = new Date().toISOString();
    this.db
      .prepare(
        `INSERT INTO loop_checkpoints (id, loop_id, iteration, type, reason, created_at)
         VALUES (?, ?, ?, ?, ?, ?)`,
      )
      .run(id, loopId, Number(iteration) || 0, String(type || 'iteration'), reason, now);
    this.updateLoop(loopId, { last_checkpoint_id: id });
    return {
      id,
      loop_id: loopId,
      iteration: Number(iteration) || 0,
      type,
      reason,
      created_at: now,
    };
  }

  listLoopCheckpoints(loopId, { limit = 50 } = {}) {
    const clampedLimit = Math.max(1, Math.min(Number(limit) || 50, 100));
    return this.db
      .prepare('SELECT * FROM loop_checkpoints WHERE loop_id = ? ORDER BY created_at DESC LIMIT ?')
      .all(loopId, clampedLimit);
  }

  getLoopDetail(loopId, { iterationsLimit = 50 } = {}) {
    const loop = this.getLoop(loopId);
    if (!loop) return null;
    const iterations = this.listLoopIterations(loopId, { limit: iterationsLimit });
    const checkpoints = this.listLoopCheckpoints(loopId, { limit: 50 });
    const totalDuration = iterations.reduce((sum, item) => sum + item.duration_ms, 0);
    const totalRetries = iterations.reduce((sum, item) => sum + item.retry_count, 0);
    const failedIters = iterations.filter((item) => item.errors.length > 0).length;
    const avgIterationMs =
      iterations.length > 0 ? Math.round(totalDuration / iterations.length) : 0;
    const toolSuccessRate =
      iterations.length > 0
        ? Number(((iterations.length - failedIters) / iterations.length).toFixed(2))
        : 1;

    return {
      loop,
      analytics: {
        total_iterations: iterations.length || loop.current_iteration,
        total_tokens: loop.total_tokens,
        total_cost_cents: loop.total_cost_cents,
        avg_iteration_ms: avgIterationMs,
        tool_success_rate: toolSuccessRate,
        total_errors: loop.total_errors,
        total_retries: totalRetries,
        last_activity: loop.last_activity_at,
      },
      tasks: [
        {
          id: `task_${loop.loop_id}`,
          loop_id: loop.loop_id,
          parent_task_id: null,
          sequence_number: 1,
          title: loop.task,
          description: loop.task,
          acceptance_criteria: null,
          tools_likely_needed: ['stateset-commerce'],
          depends_on: [],
          status: loop.status,
          assigned_iteration: loop.current_iteration || 1,
          result_summary:
            iterations.length > 0 ? iterations[iterations.length - 1].context_summary : null,
          estimated_iterations: 1,
          actual_iterations: iterations.length,
          started_at: loop.started_at,
          completed_at: loop.completed_at,
          created_at: loop.created_at,
        },
      ],
      iterations,
      checkpoints,
    };
  }

  listLoops({ limit = 50, offset = 0, query = null } = {}) {
    const clampedLimit = Math.max(1, Math.min(Number(limit) || 50, 200));
    const clampedOffset = Math.max(0, Number(offset) || 0);
    let rows;
    if (query && String(query).trim()) {
      const pattern = `%${String(query).trim().toLowerCase()}%`;
      rows = this.db
        .prepare(
          `SELECT * FROM autonomous_loops
           WHERE LOWER(task) LIKE ? OR LOWER(loop_id) LIKE ?
           ORDER BY updated_at DESC LIMIT ? OFFSET ?`,
        )
        .all(pattern, pattern, clampedLimit, clampedOffset);
    } else {
      rows = this.db
        .prepare('SELECT * FROM autonomous_loops ORDER BY updated_at DESC LIMIT ? OFFSET ?')
        .all(clampedLimit, clampedOffset);
    }
    return rows.map((row) => this._mapLoop(row));
  }

  _mapLoop(row) {
    return {
      id: row.loop_id,
      loop_id: row.loop_id,
      chat_id: row.chat_id,
      task: row.task,
      title: row.task,
      status: row.status,
      current_iteration: row.current_iteration,
      max_iterations: row.max_iterations,
      can_resume: row.status === 'paused' || row.status === 'needs_review',
      last_checkpoint_id: row.last_checkpoint_id,
      started_at: row.started_at || row.created_at,
      paused_at: row.paused_at,
      completed_at: row.completed_at || null,
      total_tokens: row.total_tokens,
      total_cost_cents: row.total_cost_cents,
      total_errors: row.total_errors,
      created_at: row.created_at,
      updated_at: row.updated_at,
      last_activity_at: row.last_activity_at,
      progress:
        row.status === 'completed'
          ? 1
          : row.max_iterations > 0
            ? Math.min(0.95, row.current_iteration / row.max_iterations)
            : 0,
    };
  }

  // ============================================================================
  // Escalations / Approvals
  // ============================================================================

  createEscalation({
    id = null,
    loopId,
    chatId = null,
    approvalRequestId = null,
    iteration = 1,
    type = 'tool_approval',
    severity = 'medium',
    title,
    description = null,
    errorDetails = null,
    suggestedActions = ['approve', 'deny'],
    toolCallId = null,
    toolName = null,
    toolInput = null,
    timeoutAt = null,
  }) {
    const escId = id || `esc_${crypto.randomUUID().slice(0, 12)}`;
    const now = new Date().toISOString();
    const resolvedLoopId = loopId || chatId || `loop_${escId}`;
    this.db
      .prepare(
        `INSERT INTO escalations (
          id, loop_id, chat_id, approval_request_id, iteration, type, severity, title,
          description, error_details, suggested_actions_json, status,
          tool_call_id, tool_name, tool_input_json, timeout_at, created_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'pending', ?, ?, ?, ?, ?)`,
      )
      .run(
        escId,
        resolvedLoopId,
        chatId,
        approvalRequestId,
        iteration,
        type,
        severity,
        String(title || 'Approval required'),
        description,
        errorDetails,
        JSON.stringify(suggestedActions),
        toolCallId,
        toolName,
        toolInput !== null && toolInput !== undefined ? JSON.stringify(toolInput) : null,
        timeoutAt,
        now,
      );
    return this.getEscalation(escId);
  }

  getEscalation(id) {
    const row = this.db.prepare('SELECT * FROM escalations WHERE id = ?').get(id);
    return row ? this._mapEscalation(row) : null;
  }

  listEscalations({ status = null, loopId = null, limit = 50, offset = 0 } = {}) {
    const clampedLimit = Math.max(1, Math.min(Number(limit) || 50, 250));
    const clampedOffset = Math.max(0, Number(offset) || 0);
    const clauses = [];
    const params = [];
    if (status) {
      clauses.push('status = ?');
      params.push(status);
    }
    if (loopId) {
      clauses.push('loop_id = ?');
      params.push(loopId);
    }
    const where = clauses.length > 0 ? `WHERE ${clauses.join(' AND ')}` : '';
    const totalRow = this.db
      .prepare(`SELECT COUNT(*) AS count FROM escalations ${where}`)
      .get(...params);
    const rows = this.db
      .prepare(
        `SELECT * FROM escalations ${where} ORDER BY created_at DESC, id ASC LIMIT ? OFFSET ?`,
      )
      .all(...params, clampedLimit, clampedOffset);

    return {
      items: rows.map((row) => this._mapEscalation(row)),
      total: Number(totalRow?.count ?? 0),
    };
  }

  resolveEscalation(id, { action, resolution = null, modifiedApproach = null, resolvedBy = null }) {
    const current = this.getEscalation(id);
    if (!current) return null;
    const statusByAction = {
      approve: 'approved',
      modify: 'modified',
      deny: 'denied',
      abort: 'aborted',
      dismiss: 'dismissed',
    };
    const nextStatus = statusByAction[action] || 'resolved';
    const now = new Date().toISOString();
    this.db
      .prepare(
        `UPDATE escalations
         SET status = ?, resolution = ?, modified_approach = ?, resolved_by = ?, resolved_at = ?
         WHERE id = ?`,
      )
      .run(nextStatus, resolution, modifiedApproach, resolvedBy, now, id);
    return this.getEscalation(id);
  }

  _mapEscalation(row) {
    return {
      id: row.id,
      loop_id: row.loop_id,
      chat_id: row.chat_id,
      approval_request_id: row.approval_request_id,
      iteration: row.iteration,
      type: row.type,
      severity: row.severity,
      title: row.title,
      task: row.description || row.title,
      description: row.description,
      error_details: row.error_details,
      suggested_actions: safeJsonParse(row.suggested_actions_json, ['approve', 'deny']),
      status: row.status,
      resolution: row.resolution,
      modified_approach: row.modified_approach,
      resolved_by: row.resolved_by,
      resolved_at: row.resolved_at,
      tool_call_id: row.tool_call_id,
      tool_name: row.tool_name,
      tool_input: safeJsonParse(row.tool_input_json, null),
      timeout_at: row.timeout_at,
      created_at: row.created_at,
    };
  }

  // ============================================================================
  // Schedules & Runs
  // ============================================================================

  createSchedule({
    id = null,
    name,
    task,
    intervalMinutes = 60,
    timezone = 'UTC',
    isActive = true,
    budgetCents = null,
  }) {
    const schedId = id || `sched_${crypto.randomUUID().slice(0, 12)}`;
    const now = Date.now();
    const createdAt = new Date(now).toISOString();
    const interval = Math.max(1, Number(intervalMinutes) || 60);
    const nextRunAt = isActive ? new Date(now + interval * 60_000).toISOString() : null;

    this.db
      .prepare(
        `INSERT INTO schedules (
          id, name, task, interval_minutes, timezone, is_active, budget_cents,
          next_run_at, created_at, updated_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
      )
      .run(
        schedId,
        String(name || 'Scheduled workflow').trim(),
        String(task || '').trim(),
        interval,
        String(timezone || 'UTC'),
        isActive ? 1 : 0,
        Number.isFinite(Number(budgetCents)) ? Number(budgetCents) : null,
        nextRunAt,
        createdAt,
        createdAt,
      );
    return this.getSchedule(schedId);
  }

  getSchedule(id) {
    const row = this.db.prepare('SELECT * FROM schedules WHERE id = ?').get(id);
    return row ? this._mapSchedule(row) : null;
  }

  updateSchedule(id, updates = {}) {
    const current = this.getSchedule(id);
    if (!current) return null;
    const now = new Date().toISOString();
    const isActive =
      updates.is_active !== undefined
        ? Boolean(updates.is_active)
        : updates.isActive !== undefined
          ? Boolean(updates.isActive)
          : current.is_active;
    const intervalMinutes = Number(
      updates.interval_minutes ?? updates.intervalMinutes ?? current.interval_minutes,
    );
    const nextRunAt = isActive
      ? (updates.next_run_at ??
        current.next_run_at ??
        new Date(Date.now() + intervalMinutes * 60_000).toISOString())
      : null;

    this.db
      .prepare(
        `UPDATE schedules
         SET name = ?, task = ?, interval_minutes = ?, timezone = ?, is_active = ?,
             next_run_at = ?, updated_at = ?
         WHERE id = ?`,
      )
      .run(
        updates.name ?? current.name,
        updates.task ?? current.task,
        intervalMinutes,
        updates.timezone ?? current.timezone,
        isActive ? 1 : 0,
        nextRunAt,
        now,
        id,
      );
    return this.getSchedule(id);
  }

  deleteSchedule(id) {
    const res = this.db.prepare('DELETE FROM schedules WHERE id = ?').run(id);
    return res.changes > 0;
  }

  listSchedules({ limit = 100, offset = 0 } = {}) {
    const clampedLimit = Math.max(1, Math.min(Number(limit) || 100, 500));
    const clampedOffset = Math.max(0, Number(offset) || 0);
    const rows = this.db
      .prepare('SELECT * FROM schedules ORDER BY created_at DESC LIMIT ? OFFSET ?')
      .all(clampedLimit, clampedOffset);
    return rows.map((row) => this._mapSchedule(row));
  }

  listDueSchedules(nowIso = new Date().toISOString()) {
    const rows = this.db
      .prepare(
        `SELECT * FROM schedules
         WHERE is_active = 1 AND next_run_at IS NOT NULL AND next_run_at <= ?
         ORDER BY next_run_at ASC LIMIT 50`,
      )
      .all(nowIso);
    return rows.map((row) => this._mapSchedule(row));
  }

  recordScheduleRun(
    scheduleId,
    {
      trigger = 'manual',
      status = 'completed',
      sessionId = null,
      resultSummary = null,
      error = null,
    },
  ) {
    const runId = `run_${crypto.randomUUID().slice(0, 12)}`;
    const now = new Date().toISOString();
    this.db
      .prepare(
        `INSERT INTO schedule_runs (
          id, schedule_id, trigger, status, session_id, result_summary, error, started_at, completed_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)`,
      )
      .run(runId, scheduleId, trigger, status, sessionId, resultSummary, error, now, now);

    const schedule = this.getSchedule(scheduleId);
    if (schedule) {
      const nextRunAt = schedule.is_active
        ? new Date(Date.now() + schedule.interval_minutes * 60_000).toISOString()
        : null;
      this.db
        .prepare(
          `UPDATE schedules
           SET last_run_at = ?, last_run_status = ?, next_run_at = ?,
               total_runs = total_runs + 1,
               success_runs = success_runs + ?,
               failure_runs = failure_runs + ?,
               updated_at = ?
           WHERE id = ?`,
        )
        .run(
          now,
          status,
          nextRunAt,
          status === 'completed' ? 1 : 0,
          status === 'failed' ? 1 : 0,
          now,
          scheduleId,
        );
    }

    return {
      id: runId,
      schedule_id: scheduleId,
      trigger,
      status,
      session_id: sessionId,
      result_summary: resultSummary,
      error,
      started_at: now,
      completed_at: now,
    };
  }

  listScheduleRuns(scheduleId, { limit = 20, offset = 0 } = {}) {
    const clampedLimit = Math.max(1, Math.min(Number(limit) || 20, 50));
    const clampedOffset = Math.max(0, Number(offset) || 0);
    const rows = scheduleId
      ? this.db
          .prepare(
            `SELECT * FROM schedule_runs WHERE schedule_id = ?
             ORDER BY started_at DESC LIMIT ? OFFSET ?`,
          )
          .all(scheduleId, clampedLimit + 1, clampedOffset)
      : this.db
          .prepare('SELECT * FROM schedule_runs ORDER BY started_at DESC LIMIT ? OFFSET ?')
          .all(clampedLimit + 1, clampedOffset);

    const hasMore = rows.length > clampedLimit;
    const sliced = hasMore ? rows.slice(0, clampedLimit) : rows;
    return {
      runs: sliced,
      has_more: hasMore,
      next_cursor: hasMore ? String(clampedOffset + clampedLimit) : null,
    };
  }

  _mapSchedule(row) {
    return {
      id: row.id,
      name: row.name,
      task: row.task,
      interval_minutes: row.interval_minutes,
      timezone: row.timezone,
      is_active: Boolean(row.is_active),
      budget_cents: row.budget_cents,
      next_run_at: row.next_run_at,
      last_run_at: row.last_run_at,
      last_run_status: row.last_run_status,
      total_runs: row.total_runs,
      success_runs: row.success_runs,
      failure_runs: row.failure_runs,
      created_at: row.created_at,
      updated_at: row.updated_at,
    };
  }

  // ============================================================================
  // MCP Config, Feedback, Push, Analytics, Events
  // ============================================================================

  getMcpConfig() {
    const row = this.db.prepare('SELECT * FROM mcp_config WHERE id = 1').get();
    if (!row) {
      return {
        enabledServers: null,
        enabledTools: null,
        enabledBaseTools: null,
        persona: 'ops',
        updatedBy: null,
        updatedAt: null,
      };
    }
    return {
      enabledServers: safeJsonParse(row.enabled_servers_json, null),
      enabledTools: safeJsonParse(row.enabled_tools_json, null),
      enabledBaseTools: safeJsonParse(row.enabled_base_tools_json, null),
      persona: row.persona || 'ops',
      updatedBy: row.updated_by || null,
      updatedAt: row.updated_at || null,
    };
  }

  saveMcpConfig(update, updatedBy = null) {
    const current = this.getMcpConfig();
    const next = {
      enabledServers:
        update.enabledServers !== undefined ? update.enabledServers : current.enabledServers,
      enabledTools: update.enabledTools !== undefined ? update.enabledTools : current.enabledTools,
      enabledBaseTools:
        update.enabledBaseTools !== undefined ? update.enabledBaseTools : current.enabledBaseTools,
      persona: update.persona !== undefined ? update.persona : current.persona,
      updatedBy: updatedBy || current.updatedBy,
      updatedAt: new Date().toISOString(),
    };

    this.db
      .prepare(
        `INSERT INTO mcp_config (
          id, enabled_servers_json, enabled_tools_json, enabled_base_tools_json,
          persona, updated_by, updated_at
        ) VALUES (1, ?, ?, ?, ?, ?, ?)
        ON CONFLICT(id) DO UPDATE SET
          enabled_servers_json = excluded.enabled_servers_json,
          enabled_tools_json = excluded.enabled_tools_json,
          enabled_base_tools_json = excluded.enabled_base_tools_json,
          persona = excluded.persona,
          updated_by = excluded.updated_by,
          updated_at = excluded.updated_at`,
      )
      .run(
        next.enabledServers === null ? null : JSON.stringify(next.enabledServers),
        next.enabledTools === null ? null : JSON.stringify(next.enabledTools),
        next.enabledBaseTools === null ? null : JSON.stringify(next.enabledBaseTools),
        next.persona,
        next.updatedBy,
        next.updatedAt,
      );

    return next;
  }

  saveMessageFeedback({ chatId = null, messageId, principalId = null, rating, comment = null }) {
    const id = `fb_${crypto.randomUUID().slice(0, 12)}`;
    const now = new Date().toISOString();
    this.db
      .prepare(
        `INSERT INTO message_feedback (id, chat_id, message_id, principal_id, rating, comment, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)`,
      )
      .run(id, chatId, String(messageId), principalId, String(rating), comment, now);
    return { id, chatId, messageId, rating, createdAt: now };
  }

  registerPushToken({ token, principalId, platform = null, deviceLabel = null }) {
    const now = new Date().toISOString();
    this.db
      .prepare(
        `INSERT INTO push_registrations (token, principal_id, platform, device_label, updated_at)
         VALUES (?, ?, ?, ?, ?)
         ON CONFLICT(token) DO UPDATE SET
           principal_id = excluded.principal_id,
           platform = excluded.platform,
           device_label = excluded.device_label,
           updated_at = excluded.updated_at`,
      )
      .run(String(token), String(principalId), platform, deviceLabel, now);
    return { token, principalId, platform, updatedAt: now };
  }

  unregisterPushToken(token) {
    const res = this.db
      .prepare('DELETE FROM push_registrations WHERE token = ?')
      .run(String(token));
    return res.changes > 0;
  }

  listPushTokens() {
    return this.db.prepare('SELECT * FROM push_registrations ORDER BY updated_at DESC').all();
  }

  getAnalyticsSummary({ range = '7d' } = {}) {
    const days = range === '30d' ? 30 : 7;
    const end = new Date();
    const start = new Date(end.getTime() - days * 24 * 60 * 60 * 1000);
    const startIso = start.toISOString();
    const period = { start: startIso, end: end.toISOString(), range: days === 30 ? '30d' : '7d' };

    const convRow = this.db
      .prepare('SELECT COUNT(*) AS count FROM chat_sessions WHERE updated_at >= ?')
      .get(startIso);
    const msgRow = this.db
      .prepare(
        `SELECT
          COUNT(*) AS total,
          SUM(CASE WHEN from_agent = 1 THEN 1 ELSE 0 END) AS agent_count,
          SUM(CASE WHEN from_agent = 0 THEN 1 ELSE 0 END) AS user_count
         FROM chat_messages WHERE created_at >= ?`,
      )
      .get(startIso);
    const activeRow = this.db
      .prepare(
        `SELECT COUNT(*) AS count FROM autonomous_loops WHERE status IN ('running','pending','paused','needs_review')`,
      )
      .get();
    const loopStats = this.db
      .prepare(
        `SELECT
          COUNT(*) AS total_loops,
          SUM(CASE WHEN status = 'completed' THEN 1 ELSE 0 END) AS completed_loops,
          SUM(CASE WHEN status = 'failed' THEN 1 ELSE 0 END) AS failed_loops,
          COALESCE(SUM(total_tokens), 0) AS total_tokens,
          COALESCE(SUM(total_cost_cents), 0) AS total_cost_cents,
          COALESCE(SUM(current_iteration), 0) AS total_iterations
         FROM autonomous_loops WHERE created_at >= ?`,
      )
      .get(startIso);

    const toolUsage = this.getToolUsage({ range });
    const totalMessages = Number(msgRow?.total ?? 0);
    const agentMessages = Number(msgRow?.agent_count ?? 0);
    const userMessages = Number(msgRow?.user_count ?? 0);
    const totalLoops = Number(loopStats?.total_loops ?? 0);
    const completedLoops = Number(loopStats?.completed_loops ?? 0);

    return {
      chat: {
        totalConversations: Number(convRow?.count ?? 0),
        totalMessages,
        agentMessages,
        userMessages,
        agentUserRatio: userMessages > 0 ? Number((agentMessages / userMessages).toFixed(2)) : 0,
        totalToolCalls: toolUsage.total,
        activeSessions: Number(activeRow?.count ?? 0),
        period,
      },
      org: {
        total_loops: totalLoops,
        completed_loops: completedLoops,
        failed_loops: Number(loopStats?.failed_loops ?? 0),
        loop_completion_rate: totalLoops > 0 ? Number((completedLoops / totalLoops).toFixed(2)) : 0,
        total_tokens: Number(loopStats?.total_tokens ?? 0),
        total_cost_cents: Number(loopStats?.total_cost_cents ?? 0),
        avg_tokens_per_loop:
          totalLoops > 0 ? Math.round(Number(loopStats?.total_tokens ?? 0) / totalLoops) : 0,
        avg_cost_per_loop:
          totalLoops > 0 ? Math.round(Number(loopStats?.total_cost_cents ?? 0) / totalLoops) : 0,
        total_iterations: Number(loopStats?.total_iterations ?? 0),
        avg_iterations_per_loop:
          totalLoops > 0
            ? Number((Number(loopStats?.total_iterations ?? 0) / totalLoops).toFixed(2))
            : 0,
        top_tools: toolUsage.data.slice(0, 10).map((t) => ({
          name: t.tool,
          count: t.count,
          success_rate: t.count > 0 ? Number((t.successCount / t.count).toFixed(2)) : 1,
        })),
      },
    };
  }

  getMessagesOverTime({ range = '7d' } = {}) {
    const days = range === '30d' ? 30 : 7;
    const end = new Date();
    const start = new Date(end.getTime() - days * 24 * 60 * 60 * 1000);
    const startIso = start.toISOString();

    const rows = this.db
      .prepare(
        `SELECT
          SUBSTR(created_at, 1, 10) AS day,
          COUNT(*) AS total,
          SUM(CASE WHEN from_agent = 1 THEN 1 ELSE 0 END) AS agent,
          SUM(CASE WHEN from_agent = 0 THEN 1 ELSE 0 END) AS user
         FROM chat_messages
         WHERE created_at >= ?
         GROUP BY day
         ORDER BY day ASC`,
      )
      .all(startIso);

    return {
      data: rows.map((row) => ({
        date: row.day,
        total: Number(row.total ?? 0),
        agent: Number(row.agent ?? 0),
        user: Number(row.user ?? 0),
      })),
      period: { start: startIso, end: end.toISOString(), range: days === 30 ? '30d' : '7d' },
    };
  }

  getToolUsage({ range = '7d' } = {}) {
    const days = range === '30d' ? 30 : 7;
    const end = new Date();
    const start = new Date(end.getTime() - days * 24 * 60 * 60 * 1000);
    const startIso = start.toISOString();

    const rows = this.db
      .prepare(
        `SELECT tool_calls_json FROM chat_messages
         WHERE created_at >= ? AND tool_calls_json IS NOT NULL`,
      )
      .all(startIso);

    const byTool = new Map();
    let total = 0;

    for (const row of rows) {
      const list = safeJsonParse(row.tool_calls_json, []);
      if (!Array.isArray(list)) continue;
      for (const tc of list) {
        if (!tc || typeof tc !== 'object') continue;
        const toolName = String(tc.name || tc.tool_name || 'unknown');
        const server = String(tc.server || 'stateset-commerce');
        const key = `${server}:${toolName}`;
        const existing = byTool.get(key) || {
          tool: toolName,
          server,
          count: 0,
          successCount: 0,
          errorCount: 0,
        };
        existing.count += 1;
        if (tc.status === 'error' || tc.isError === true) {
          existing.errorCount += 1;
        } else {
          existing.successCount += 1;
        }
        byTool.set(key, existing);
        total += 1;
      }
    }

    const data = [...byTool.values()].sort((a, b) => b.count - a.count);
    return {
      data,
      total,
      period: { start: startIso, end: end.toISOString(), range: days === 30 ? '30d' : '7d' },
    };
  }

  getLastEventSeq() {
    const row = this.db.prepare('SELECT MAX(seq) AS max_seq FROM server_events').get();
    return Number(row?.max_seq ?? 0);
  }

  appendEvent({ type, sessionId = null, payload = {}, createdAt = new Date().toISOString() }) {
    const res = this.db
      .prepare(
        'INSERT INTO server_events (type, session_id, payload_json, created_at) VALUES (?, ?, ?, ?)',
      )
      .run(String(type), sessionId ? String(sessionId) : null, JSON.stringify(payload), createdAt);
    return res.lastInsertRowid;
  }

  listEventsSince(afterSeq = 0, { sessionId = null, limit = 200 } = {}) {
    const clampedLimit = Math.max(1, Math.min(Number(limit) || 200, 500));
    const rows = sessionId
      ? this.db
          .prepare(
            `SELECT * FROM server_events WHERE seq > ? AND session_id = ? ORDER BY seq ASC LIMIT ?`,
          )
          .all(afterSeq, sessionId, clampedLimit)
      : this.db
          .prepare('SELECT * FROM server_events WHERE seq > ? ORDER BY seq ASC LIMIT ?')
          .all(afterSeq, clampedLimit);
    return rows.map((row) => ({
      seq: row.seq,
      id: String(row.seq),
      type: row.type,
      session_id: row.session_id,
      timestamp: row.created_at,
      payload: safeJsonParse(row.payload_json, {}),
    }));
  }

  listRecentEvents({ limit = 50, sessionId = null, types = null } = {}) {
    const clampedLimit = Math.max(1, Math.min(Number(limit) || 50, 200));
    const fetchLimit =
      Array.isArray(types) && types.length > 0 ? Math.min(clampedLimit * 4, 500) : clampedLimit;
    const rows = sessionId
      ? this.db
          .prepare('SELECT * FROM server_events WHERE session_id = ? ORDER BY seq DESC LIMIT ?')
          .all(sessionId, fetchLimit)
      : this.db.prepare('SELECT * FROM server_events ORDER BY seq DESC LIMIT ?').all(fetchLimit);
    const parsed = rows.map((row) => ({
      seq: row.seq,
      id: String(row.seq),
      type: row.type,
      session_id: row.session_id,
      timestamp: row.created_at,
      payload: safeJsonParse(row.payload_json, {}),
    }));
    if (Array.isArray(types) && types.length > 0) {
      return parsed
        .filter((ev) => types.some((t) => ev.type === t || ev.type.startsWith(`${t}.`)))
        .slice(0, clampedLimit);
    }
    return parsed.slice(0, clampedLimit);
  }

  // ============================================================================
  // Webhook Sources & Events
  // ============================================================================

  upsertWebhookSource({
    source,
    secret = null,
    description = null,
    autoTask = null,
    reconcile = null,
    enabled = true,
  }) {
    const cleanSource = String(source || '')
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9._-]/g, '');
    if (!cleanSource) throw new Error('Invalid webhook source name.');
    const now = new Date().toISOString();
    const existing = this.db
      .prepare('SELECT * FROM webhook_sources WHERE source = ?')
      .get(cleanSource);
    const resolvedSecret =
      secret && String(secret).trim()
        ? String(secret).trim()
        : existing?.secret || `whsec_${crypto.randomBytes(24).toString('base64url')}`;
    const resolvedAutoTask =
      autoTask !== null ? String(autoTask).trim() || null : (existing?.auto_task ?? null);
    const resolvedReconcile =
      reconcile !== null ? Boolean(reconcile) : Boolean(existing?.reconcile);

    this.db
      .prepare(
        `INSERT INTO webhook_sources (source, secret, description, auto_task, reconcile, enabled, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(source) DO UPDATE SET
           secret = excluded.secret,
           description = excluded.description,
           auto_task = excluded.auto_task,
           reconcile = excluded.reconcile,
           enabled = excluded.enabled,
           updated_at = excluded.updated_at`,
      )
      .run(
        cleanSource,
        resolvedSecret,
        description !== null ? String(description) : (existing?.description ?? null),
        resolvedAutoTask,
        resolvedReconcile ? 1 : 0,
        enabled ? 1 : 0,
        existing?.created_at || now,
        now,
      );

    return {
      source: cleanSource,
      secret: resolvedSecret,
      description: description !== null ? String(description) : (existing?.description ?? null),
      autoTask: resolvedAutoTask,
      reconcile: resolvedReconcile,
      enabled: Boolean(enabled),
      createdAt: existing?.created_at || now,
      updatedAt: now,
    };
  }

  getWebhookSource(source) {
    const clean = String(source || '')
      .trim()
      .toLowerCase();
    const row = this.db.prepare('SELECT * FROM webhook_sources WHERE source = ?').get(clean);
    if (!row) return null;
    return {
      source: row.source,
      secret: row.secret,
      description: row.description,
      autoTask: row.auto_task || null,
      reconcile: Boolean(row.reconcile),
      enabled: Boolean(row.enabled),
      createdAt: row.created_at,
      updatedAt: row.updated_at,
    };
  }

  listWebhookSources() {
    const rows = this.db.prepare('SELECT * FROM webhook_sources ORDER BY source ASC').all();
    return rows.map((row) => ({
      source: row.source,
      description: row.description,
      autoTask: row.auto_task || null,
      reconcile: Boolean(row.reconcile),
      enabled: Boolean(row.enabled),
      hasSecret: Boolean(row.secret),
      createdAt: row.created_at,
      updatedAt: row.updated_at,
    }));
  }

  deleteWebhookSource(source) {
    const clean = String(source || '')
      .trim()
      .toLowerCase();
    const res = this.db.prepare('DELETE FROM webhook_sources WHERE source = ?').run(clean);
    return res.changes > 0;
  }

  recordWebhookEvent({
    source,
    eventType,
    externalEventId = null,
    verified = true,
    payload = {},
    reconciliation = null,
  }) {
    const cleanSource = String(source).toLowerCase();
    const cleanExtId =
      externalEventId !== null && externalEventId !== undefined && String(externalEventId).trim()
        ? String(externalEventId).trim()
        : null;

    if (cleanExtId) {
      const existing = this.db
        .prepare('SELECT * FROM webhook_events WHERE source = ? AND external_event_id = ?')
        .get(cleanSource, cleanExtId);
      if (existing) {
        return {
          id: existing.id,
          source: existing.source,
          event_type: existing.event_type,
          external_event_id: existing.external_event_id || null,
          verified: Boolean(existing.verified),
          payload: safeJsonParse(existing.payload_json, {}),
          reconciliation: existing.reconciliation_json
            ? safeJsonParse(existing.reconciliation_json, null)
            : null,
          received_at: existing.received_at,
          duplicate: true,
        };
      }
    }

    const id = `whev_${crypto.randomUUID().slice(0, 12)}`;
    const receivedAt = new Date().toISOString();
    try {
      this.db
        .prepare(
          `INSERT INTO webhook_events (id, source, event_type, external_event_id, verified, payload_json, reconciliation_json, received_at)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?)`,
        )
        .run(
          id,
          cleanSource,
          String(eventType || 'event'),
          cleanExtId,
          verified ? 1 : 0,
          JSON.stringify(payload),
          reconciliation ? JSON.stringify(reconciliation) : null,
          receivedAt,
        );
    } catch (err) {
      if (cleanExtId && /unique/i.test(String(err?.message || ''))) {
        const existing = this.db
          .prepare('SELECT * FROM webhook_events WHERE source = ? AND external_event_id = ?')
          .get(cleanSource, cleanExtId);
        if (existing) {
          return {
            id: existing.id,
            source: existing.source,
            event_type: existing.event_type,
            external_event_id: existing.external_event_id || null,
            verified: Boolean(existing.verified),
            payload: safeJsonParse(existing.payload_json, {}),
            reconciliation: existing.reconciliation_json
              ? safeJsonParse(existing.reconciliation_json, null)
              : null,
            received_at: existing.received_at,
            duplicate: true,
          };
        }
      }
      throw err;
    }

    return {
      id,
      source: cleanSource,
      event_type: eventType,
      external_event_id: cleanExtId,
      verified: Boolean(verified),
      payload,
      reconciliation,
      received_at: receivedAt,
      duplicate: false,
    };
  }

  updateWebhookEventReconciliation(id, reconciliation) {
    this.db
      .prepare('UPDATE webhook_events SET reconciliation_json = ? WHERE id = ?')
      .run(reconciliation ? JSON.stringify(reconciliation) : null, String(id));
  }

  countReconciledWebhooks() {
    const row = this.db
      .prepare(
        `SELECT COUNT(*) AS count FROM webhook_events
         WHERE reconciliation_json LIKE '%"status":"reconciled"%'`,
      )
      .get();
    return Number(row?.count || 0);
  }

  listWebhookEvents({ source = null, limit = 50 } = {}) {
    const clampedLimit = Math.max(1, Math.min(Number(limit) || 50, 200));
    const rows = source
      ? this.db
          .prepare(
            'SELECT * FROM webhook_events WHERE source = ? ORDER BY received_at DESC LIMIT ?',
          )
          .all(String(source).toLowerCase(), clampedLimit)
      : this.db
          .prepare('SELECT * FROM webhook_events ORDER BY received_at DESC LIMIT ?')
          .all(clampedLimit);
    return rows.map((row) => ({
      id: row.id,
      source: row.source,
      event_type: row.event_type,
      external_event_id: row.external_event_id || null,
      verified: Boolean(row.verified),
      payload: safeJsonParse(row.payload_json, {}),
      reconciliation: row.reconciliation_json ? safeJsonParse(row.reconciliation_json, null) : null,
      received_at: row.received_at,
    }));
  }

  // ============================================================================
  // Outbound Webhooks & Delivery Log
  // ============================================================================

  createOutboundWebhook({ name, url, secret = null, events = ['*'], enabled = true }) {
    const id = `owh_${crypto.randomUUID().slice(0, 12)}`;
    const now = new Date().toISOString();
    const cleanName = String(name || '').trim() || 'Outbound Webhook';
    const cleanUrl = String(url || '').trim();
    const resolvedSecret =
      secret && String(secret).trim()
        ? String(secret).trim()
        : `whsec_${crypto.randomBytes(24).toString('base64url')}`;
    const eventList =
      Array.isArray(events) && events.length > 0
        ? events.map((e) => String(e).trim()).filter(Boolean)
        : ['*'];

    this.db
      .prepare(
        `INSERT INTO outbound_webhooks (id, name, url, secret, events_json, enabled, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)`,
      )
      .run(
        id,
        cleanName,
        cleanUrl,
        resolvedSecret,
        JSON.stringify(eventList),
        enabled ? 1 : 0,
        now,
        now,
      );

    return {
      id,
      name: cleanName,
      url: cleanUrl,
      secret: resolvedSecret,
      events: eventList,
      enabled: Boolean(enabled),
      createdAt: now,
      updatedAt: now,
    };
  }

  getOutboundWebhook(id) {
    const row = this.db.prepare('SELECT * FROM outbound_webhooks WHERE id = ?').get(String(id));
    if (!row) return null;
    return {
      id: row.id,
      name: row.name,
      url: row.url,
      secret: row.secret,
      events: safeJsonParse(row.events_json, ['*']),
      enabled: Boolean(row.enabled),
      createdAt: row.created_at,
      updatedAt: row.updated_at,
    };
  }

  listOutboundWebhooks({ includeSecrets = false } = {}) {
    const rows = this.db.prepare('SELECT * FROM outbound_webhooks ORDER BY created_at DESC').all();
    return rows.map((row) => ({
      id: row.id,
      name: row.name,
      url: row.url,
      ...(includeSecrets ? { secret: row.secret } : { hasSecret: Boolean(row.secret) }),
      events: safeJsonParse(row.events_json, ['*']),
      enabled: Boolean(row.enabled),
      createdAt: row.created_at,
      updatedAt: row.updated_at,
    }));
  }

  deleteOutboundWebhook(id) {
    const res = this.db.prepare('DELETE FROM outbound_webhooks WHERE id = ?').run(String(id));
    return res.changes > 0;
  }

  recordOutboundDelivery({
    id = null,
    webhookId,
    eventType,
    statusCode = null,
    ok = false,
    durationMs = 0,
    error = null,
    payload = null,
  }) {
    const deliveryId = id || `dlv_${crypto.randomUUID().slice(0, 12)}`;
    const deliveredAt = new Date().toISOString();
    const payloadJson = payload !== null && payload !== undefined ? JSON.stringify(payload) : null;
    this.db
      .prepare(
        `INSERT INTO outbound_webhook_deliveries (id, webhook_id, event_type, status_code, ok, duration_ms, error, payload_json, delivered_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)`,
      )
      .run(
        deliveryId,
        String(webhookId),
        String(eventType),
        statusCode !== null && statusCode !== undefined ? Number(statusCode) : null,
        ok ? 1 : 0,
        Math.max(0, Math.round(Number(durationMs) || 0)),
        error ? String(error).slice(0, 500) : null,
        payloadJson,
        deliveredAt,
      );
    return {
      id: deliveryId,
      webhookId: String(webhookId),
      eventType: String(eventType),
      statusCode: statusCode !== null && statusCode !== undefined ? Number(statusCode) : null,
      ok: Boolean(ok),
      durationMs: Math.max(0, Math.round(Number(durationMs) || 0)),
      error: error ? String(error).slice(0, 500) : null,
      deliveredAt,
    };
  }

  getOutboundDelivery(id) {
    const row = this.db
      .prepare('SELECT * FROM outbound_webhook_deliveries WHERE id = ?')
      .get(String(id));
    if (!row) return null;
    return {
      id: row.id,
      webhookId: row.webhook_id,
      eventType: row.event_type,
      statusCode: row.status_code,
      ok: Boolean(row.ok),
      durationMs: row.duration_ms,
      error: row.error || null,
      payload: safeJsonParse(row.payload_json, {}),
      deliveredAt: row.delivered_at,
    };
  }

  countFailedOutboundDeliveries() {
    const row = this.db
      .prepare('SELECT COUNT(*) AS count FROM outbound_webhook_deliveries WHERE ok = 0')
      .get();
    return Number(row?.count ?? 0);
  }

  listOutboundDeliveries({ webhookId = null, limit = 50 } = {}) {
    const clampedLimit = Math.max(1, Math.min(Number(limit) || 50, 200));
    const rows = webhookId
      ? this.db
          .prepare(
            'SELECT * FROM outbound_webhook_deliveries WHERE webhook_id = ? ORDER BY delivered_at DESC LIMIT ?',
          )
          .all(String(webhookId), clampedLimit)
      : this.db
          .prepare('SELECT * FROM outbound_webhook_deliveries ORDER BY delivered_at DESC LIMIT ?')
          .all(clampedLimit);
    return rows.map((row) => ({
      id: row.id,
      webhookId: row.webhook_id,
      eventType: row.event_type,
      statusCode: row.status_code,
      ok: Boolean(row.ok),
      durationMs: row.duration_ms,
      error: row.error || null,
      deliveredAt: row.delivered_at,
    }));
  }

  checkIntegrity() {
    try {
      const row = this.db.prepare('PRAGMA quick_check').get();
      const value = row ? Object.values(row)[0] : null;
      const ok = String(value || '').toLowerCase() === 'ok';
      return { ok, detail: ok ? 'SQLite quick_check ok' : String(value || 'unknown') };
    } catch (err) {
      return { ok: false, detail: err instanceof Error ? err.message : String(err) };
    }
  }

  getOperatorPolicy() {
    const row = this.db
      .prepare('SELECT value FROM server_meta WHERE key = ?')
      .get('operator_policy');
    const parsed = safeJsonParse(row?.value, {});
    return {
      maintenanceMode: Boolean(parsed?.maintenanceMode),
      maxSingleRefundAmount:
        typeof parsed?.maxSingleRefundAmount === 'string' && parsed.maxSingleRefundAmount
          ? parsed.maxSingleRefundAmount
          : null,
      maxStoreCreditAmount:
        typeof parsed?.maxStoreCreditAmount === 'string' && parsed.maxStoreCreditAmount
          ? parsed.maxStoreCreditAmount
          : null,
      maxGiftCardAmount:
        typeof parsed?.maxGiftCardAmount === 'string' && parsed.maxGiftCardAmount
          ? parsed.maxGiftCardAmount
          : null,
      updatedAt: typeof parsed?.updatedAt === 'string' ? parsed.updatedAt : null,
      updatedBy: typeof parsed?.updatedBy === 'string' ? parsed.updatedBy : null,
    };
  }

  updateOperatorPolicy(patch = {}, actor = null) {
    const current = this.getOperatorPolicy();
    const next = { ...current };

    if (patch.maintenanceMode !== undefined) {
      if (typeof patch.maintenanceMode !== 'boolean') {
        throw new Error('maintenanceMode must be a boolean.');
      }
      next.maintenanceMode = patch.maintenanceMode;
    }
    if (patch.maxSingleRefundAmount !== undefined) {
      next.maxSingleRefundAmount = normalizePolicyCapAmount(
        patch.maxSingleRefundAmount,
        'maxSingleRefundAmount',
      );
    }
    if (patch.maxStoreCreditAmount !== undefined) {
      next.maxStoreCreditAmount = normalizePolicyCapAmount(
        patch.maxStoreCreditAmount,
        'maxStoreCreditAmount',
      );
    }
    if (patch.maxGiftCardAmount !== undefined) {
      next.maxGiftCardAmount = normalizePolicyCapAmount(
        patch.maxGiftCardAmount,
        'maxGiftCardAmount',
      );
    }

    next.updatedAt = new Date().toISOString();
    next.updatedBy = actor ? String(actor) : current.updatedBy;

    this.db
      .prepare(
        `INSERT INTO server_meta (key, value) VALUES ('operator_policy', ?)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value`,
      )
      .run(JSON.stringify(next));

    return next;
  }

  getStorefrontConfig() {
    const raw = this.getMeta('storefront_config');
    if (!raw) return { ...DEFAULT_STOREFRONT_CONFIG };
    const parsed = safeJsonParse(raw, null);
    if (!parsed || typeof parsed !== 'object') return { ...DEFAULT_STOREFRONT_CONFIG };
    try {
      return {
        ...normalizeStorefrontConfigPatch(parsed, DEFAULT_STOREFRONT_CONFIG),
        updatedAt: typeof parsed.updatedAt === 'string' ? parsed.updatedAt : null,
        updatedBy: typeof parsed.updatedBy === 'string' ? parsed.updatedBy : null,
      };
    } catch {
      return { ...DEFAULT_STOREFRONT_CONFIG };
    }
  }

  updateStorefrontConfig(patch = {}, actor = null) {
    const current = this.getStorefrontConfig();
    const next = normalizeStorefrontConfigPatch(patch, current);
    next.updatedAt = new Date().toISOString();
    next.updatedBy = actor ? String(actor) : current.updatedBy;

    this.db
      .prepare(
        `INSERT INTO server_meta (key, value) VALUES ('storefront_config', ?)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value`,
      )
      .run(JSON.stringify(next));

    return next;
  }

  getStorefrontIdempotency(key) {
    const clean = String(key || '').trim();
    if (!clean) return null;
    const now = Date.now();
    this.db.prepare('DELETE FROM storefront_idempotency WHERE expires_at <= ?').run(now);
    const row = this.db
      .prepare(
        `SELECT idempotency_key, request_hash, status_code, response_json, created_at, expires_at
         FROM storefront_idempotency
         WHERE idempotency_key = ?`,
      )
      .get(clean);
    if (!row) return null;
    const statusCode = Number(row.status_code);
    return {
      key: row.idempotency_key,
      requestHash: row.request_hash,
      statusCode: Number.isFinite(statusCode) ? statusCode : 200,
      inFlight: statusCode === 0,
      payload: safeJsonParse(row.response_json, null),
      createdAt: row.created_at,
      expiresAt: Number(row.expires_at),
    };
  }

  /**
   * Atomically claim an idempotency key with an in-flight sentinel (`status_code = 0`)
   * so concurrent checkout requests with the same `Idempotency-Key` cannot double-charge.
   */
  claimStorefrontIdempotency(key, requestHash, inFlightTtlMs = 120_000) {
    const clean = String(key || '').trim();
    if (!clean) return { claimed: true, existing: null };
    const now = Date.now();
    this.db.prepare('DELETE FROM storefront_idempotency WHERE expires_at <= ?').run(now);
    const res = this.db
      .prepare(
        `INSERT INTO storefront_idempotency (
          idempotency_key, request_hash, status_code, response_json, created_at, expires_at
        ) VALUES (?, ?, 0, 'null', ?, ?)
        ON CONFLICT(idempotency_key) DO NOTHING`,
      )
      .run(
        clean,
        String(requestHash),
        new Date(now).toISOString(),
        now + Math.max(10_000, Number(inFlightTtlMs) || 120_000),
      );
    if (Number(res?.changes || 0) > 0) {
      return { claimed: true, existing: null };
    }
    return { claimed: false, existing: this.getStorefrontIdempotency(clean) };
  }

  releaseStorefrontIdempotency(key, requestHash = null) {
    const clean = String(key || '').trim();
    if (!clean) return;
    if (requestHash) {
      this.db
        .prepare(
          'DELETE FROM storefront_idempotency WHERE idempotency_key = ? AND status_code = 0 AND request_hash = ?',
        )
        .run(clean, String(requestHash));
    } else {
      this.db
        .prepare('DELETE FROM storefront_idempotency WHERE idempotency_key = ? AND status_code = 0')
        .run(clean);
    }
  }

  saveStorefrontIdempotency(key, requestHash, statusCode, payload, ttlMs = 24 * 60 * 60 * 1000) {
    const clean = String(key || '').trim();
    if (!clean) return;
    const now = Date.now();
    this.db
      .prepare(
        `INSERT INTO storefront_idempotency (
          idempotency_key, request_hash, status_code, response_json, created_at, expires_at
        ) VALUES (?, ?, ?, ?, ?, ?)
        ON CONFLICT(idempotency_key) DO UPDATE SET
          status_code = excluded.status_code,
          response_json = excluded.response_json,
          expires_at = excluded.expires_at
        WHERE storefront_idempotency.status_code = 0
          AND storefront_idempotency.request_hash = excluded.request_hash`,
      )
      .run(
        clean,
        String(requestHash),
        Number(statusCode) || 201,
        JSON.stringify(payload),
        new Date(now).toISOString(),
        now + Math.max(60_000, Number(ttlMs) || 86_400_000),
      );
  }

  setProductMedia(sku, { imageUrl, altText = null } = {}) {
    const cleanSku = String(sku || '').trim();
    if (!cleanSku) throw new Error('SKU is required.');
    const cleanUrl = validateSafeMediaUrl(imageUrl, 'imageUrl');
    if (!cleanUrl) {
      this.db.prepare('DELETE FROM storefront_product_media WHERE sku = ?').run(cleanSku);
      return null;
    }
    const cleanAlt = altText ? String(altText).trim().slice(0, 200) : null;
    const now = new Date().toISOString();
    this.db
      .prepare(
        `INSERT INTO storefront_product_media (sku, image_url, alt_text, updated_at)
         VALUES (?, ?, ?, ?)
         ON CONFLICT(sku) DO UPDATE SET
           image_url = excluded.image_url,
           alt_text = excluded.alt_text,
           updated_at = excluded.updated_at`,
      )
      .run(cleanSku, cleanUrl, cleanAlt, now);
    return { sku: cleanSku, imageUrl: cleanUrl, altText: cleanAlt, updatedAt: now };
  }

  getProductMedia(sku) {
    const cleanSku = String(sku || '').trim();
    if (!cleanSku) return null;
    const row = this.db
      .prepare(
        'SELECT sku, image_url, alt_text, updated_at FROM storefront_product_media WHERE sku = ?',
      )
      .get(cleanSku);
    if (!row) return null;
    return {
      sku: row.sku,
      imageUrl: row.image_url,
      altText: row.alt_text || null,
      updatedAt: row.updated_at,
    };
  }

  getProductMediaMap() {
    const rows = this.db
      .prepare('SELECT sku, image_url, alt_text, updated_at FROM storefront_product_media')
      .all();
    const map = new Map();
    for (const row of rows) {
      map.set(row.sku, {
        sku: row.sku,
        imageUrl: row.image_url,
        altText: row.alt_text || null,
        updatedAt: row.updated_at,
      });
    }
    return map;
  }

  getEmailConfig() {
    const raw = this.db.prepare("SELECT value FROM server_meta WHERE key = 'email_config'").get();
    const parsed = safeJsonParse(raw?.value, {});
    return { ...DEFAULT_EMAIL_CONFIG, ...(parsed && typeof parsed === 'object' ? parsed : {}) };
  }

  updateEmailConfig(patch = {}, actor = 'operator') {
    const current = this.getEmailConfig();
    const normalized = normalizeEmailConfigPatch(patch);
    const next = {
      ...current,
      ...normalized,
      updatedAt: new Date().toISOString(),
      updatedBy: String(actor || 'operator'),
    };
    this.db
      .prepare(
        `INSERT INTO server_meta (key, value) VALUES ('email_config', ?)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value`,
      )
      .run(JSON.stringify(next));
    return next;
  }

  recordEmailDelivery({
    provider,
    template = 'custom',
    toEmail,
    subject,
    status = 'sent',
    statusCode = null,
    providerMessageId = null,
    error = null,
    durationMs = 0,
    textPreview = null,
    htmlBody = null,
    metadata = {},
  }) {
    const id = `eml_${crypto.randomBytes(8).toString('hex')}`;
    const sentAt = new Date().toISOString();
    this.db
      .prepare(
        `INSERT INTO server_email_deliveries (
          id, provider, template, to_email, subject, status, status_code,
          provider_message_id, error, duration_ms, text_preview, html_body,
          metadata_json, sent_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
      )
      .run(
        id,
        String(provider || 'capture'),
        String(template || 'custom'),
        String(toEmail || ''),
        String(subject || ''),
        String(status || 'sent'),
        statusCode !== null && statusCode !== undefined ? Number(statusCode) : null,
        providerMessageId ? String(providerMessageId) : null,
        error ? String(error) : null,
        Math.max(0, Number(durationMs) || 0),
        textPreview ? String(textPreview) : null,
        htmlBody ? String(htmlBody) : null,
        JSON.stringify(metadata || {}),
        sentAt,
      );
    return {
      id,
      provider: String(provider || 'capture'),
      template: String(template || 'custom'),
      toEmail: String(toEmail || ''),
      subject: String(subject || ''),
      status: String(status || 'sent'),
      statusCode: statusCode !== null && statusCode !== undefined ? Number(statusCode) : null,
      providerMessageId: providerMessageId ? String(providerMessageId) : null,
      error: error ? String(error) : null,
      durationMs: Math.max(0, Number(durationMs) || 0),
      textPreview: textPreview ? String(textPreview) : null,
      metadata: metadata || {},
      sentAt,
    };
  }

  listEmailDeliveries({ limit = 50, includeHtml = false } = {}) {
    const safeLimit = Math.max(1, Math.min(200, Number(limit) || 50));
    const rows = this.db
      .prepare(
        `SELECT id, provider, template, to_email, subject, status, status_code,
                provider_message_id, error, duration_ms, text_preview, html_body,
                metadata_json, sent_at
         FROM server_email_deliveries
         ORDER BY sent_at DESC
         LIMIT ?`,
      )
      .all(safeLimit);
    return rows.map((r) => ({
      id: r.id,
      provider: r.provider,
      template: r.template,
      toEmail: r.to_email,
      subject: r.subject,
      status: r.status,
      statusCode: r.status_code ?? null,
      providerMessageId: r.provider_message_id || null,
      error: r.error || null,
      durationMs: Number(r.duration_ms || 0),
      textPreview: r.text_preview || null,
      ...(includeHtml ? { htmlBody: r.html_body || null } : {}),
      metadata: safeJsonParse(r.metadata_json, {}),
      sentAt: r.sent_at,
    }));
  }

  hasRecentCartRecovery(cartId, cooldownHours = 24) {
    const clean = String(cartId || '').trim();
    if (!clean) return false;
    const cutoff = new Date(
      Date.now() - Math.max(0, Number(cooldownHours) || 0) * 3600_000,
    ).toISOString();
    const row = this.db
      .prepare(
        `SELECT id FROM storefront_cart_recovery_log
         WHERE cart_id = ? AND sent_at >= ?
         LIMIT 1`,
      )
      .get(clean, cutoff);
    return Boolean(row);
  }

  recordCartRecovery(cartId, email, deliveryId = null) {
    const id = `crec_${crypto.randomBytes(6).toString('hex')}`;
    const sentAt = new Date().toISOString();
    this.db
      .prepare(
        `INSERT INTO storefront_cart_recovery_log (id, cart_id, email, delivery_id, sent_at)
         VALUES (?, ?, ?, ?, ?)`,
      )
      .run(id, String(cartId), String(email), deliveryId ? String(deliveryId) : null, sentAt);
    return { id, cartId: String(cartId), email: String(email), deliveryId, sentAt };
  }

  listCartRecoveries({ limit = 50 } = {}) {
    const safeLimit = Math.max(1, Math.min(200, Number(limit) || 50));
    const rows = this.db
      .prepare(
        `SELECT id, cart_id, email, delivery_id, sent_at
         FROM storefront_cart_recovery_log
         ORDER BY sent_at DESC
         LIMIT ?`,
      )
      .all(safeLimit);
    return rows.map((r) => ({
      id: r.id,
      cartId: r.cart_id,
      email: r.email,
      deliveryId: r.delivery_id || null,
      sentAt: r.sent_at,
    }));
  }

  listShippingZones() {
    const rows = this.db
      .prepare(
        `SELECT id, name, countries_json, methods_json, updated_at
         FROM storefront_shipping_zones
         ORDER BY name ASC`,
      )
      .all();
    return rows.map((r) => ({
      id: r.id,
      name: r.name,
      countries: safeJsonParse(r.countries_json, []),
      methods: safeJsonParse(r.methods_json, []),
      updatedAt: r.updated_at,
    }));
  }

  upsertShippingZone(input, currency = null) {
    const cur = currency || this.getStorefrontConfig().currency || 'USD';
    const norm = normalizeShippingZone(input, cur);
    const now = new Date().toISOString();
    this.db
      .prepare(
        `INSERT INTO storefront_shipping_zones (id, name, countries_json, methods_json, updated_at)
         VALUES (?, ?, ?, ?, ?)
         ON CONFLICT(id) DO UPDATE SET
           name = excluded.name,
           countries_json = excluded.countries_json,
           methods_json = excluded.methods_json,
           updated_at = excluded.updated_at`,
      )
      .run(norm.id, norm.name, JSON.stringify(norm.countries), JSON.stringify(norm.methods), now);
    return { ...norm, updatedAt: now };
  }

  deleteShippingZone(id) {
    const clean = String(id || '').trim();
    if (!clean) return false;
    const res = this.db.prepare('DELETE FROM storefront_shipping_zones WHERE id = ?').run(clean);
    return Number(res?.changes || 0) > 0;
  }

  listTaxRules() {
    const rows = this.db
      .prepare(
        `SELECT id, country_code, region_code, rate_bps, label, tax_shipping, updated_at
         FROM storefront_tax_rules
         ORDER BY country_code ASC, region_code ASC`,
      )
      .all();
    return rows.map((r) => ({
      id: r.id,
      countryCode: r.country_code,
      regionCode: r.region_code || null,
      rateBps: Number(r.rate_bps || 0),
      label: r.label,
      taxShipping: Boolean(r.tax_shipping),
      updatedAt: r.updated_at,
    }));
  }

  upsertTaxRule(input) {
    const norm = normalizeTaxRule(input);
    const now = new Date().toISOString();
    this.db
      .prepare(
        `INSERT INTO storefront_tax_rules (
          id, country_code, region_code, rate_bps, label, tax_shipping, updated_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?)
        ON CONFLICT(id) DO UPDATE SET
          country_code = excluded.country_code,
          region_code = excluded.region_code,
          rate_bps = excluded.rate_bps,
          label = excluded.label,
          tax_shipping = excluded.tax_shipping,
          updated_at = excluded.updated_at`,
      )
      .run(
        norm.id,
        norm.countryCode,
        norm.regionCode,
        norm.rateBps,
        norm.label,
        norm.taxShipping ? 1 : 0,
        now,
      );
    return { ...norm, updatedAt: now };
  }

  deleteTaxRule(id) {
    const clean = String(id || '').trim();
    if (!clean) return false;
    const res = this.db.prepare('DELETE FROM storefront_tax_rules WHERE id = ?').run(clean);
    return Number(res?.changes || 0) > 0;
  }

  createCustomerOtpCode(email, ttlMs = 10 * 60_000) {
    const cleanEmail = String(email || '')
      .trim()
      .toLowerCase();
    if (!cleanEmail) throw new Error('Email is required.');
    const code = String(crypto.randomInt(100_000, 1_000_000));
    const codeHash = hashSecret(`otp:${cleanEmail}:${code}`);
    const now = Date.now();
    const expiresAt = now + Math.max(60_000, Number(ttlMs) || 600_000);
    this.db
      .prepare(
        `INSERT INTO storefront_customer_codes (email, code_hash, attempts, expires_at, created_at)
         VALUES (?, ?, 0, ?, ?)
         ON CONFLICT(email) DO UPDATE SET
           code_hash = excluded.code_hash,
           attempts = 0,
           expires_at = excluded.expires_at,
           created_at = excluded.created_at`,
      )
      .run(cleanEmail, codeHash, expiresAt, new Date(now).toISOString());
    return { email: cleanEmail, code, expiresAt: new Date(expiresAt).toISOString() };
  }

  verifyCustomerOtpCode(email, code) {
    const cleanEmail = String(email || '')
      .trim()
      .toLowerCase();
    const cleanCode = String(code || '').trim();
    if (!cleanEmail || !/^\d{6}$/.test(cleanCode)) {
      return { ok: false, reason: 'invalid_code' };
    }
    const row = this.db
      .prepare(
        `SELECT email, code_hash, attempts, expires_at FROM storefront_customer_codes WHERE email = ?`,
      )
      .get(cleanEmail);
    if (!row) return { ok: false, reason: 'invalid_code' };
    if (Number(row.expires_at) <= Date.now()) {
      this.db.prepare('DELETE FROM storefront_customer_codes WHERE email = ?').run(cleanEmail);
      return { ok: false, reason: 'expired' };
    }
    if (Number(row.attempts || 0) >= 5) {
      return { ok: false, reason: 'too_many_attempts' };
    }
    const presentedHash = hashSecret(`otp:${cleanEmail}:${cleanCode}`);
    const bufA = Buffer.from(presentedHash, 'utf8');
    const bufB = Buffer.from(String(row.code_hash || ''), 'utf8');
    if (bufA.length !== bufB.length || !crypto.timingSafeEqual(bufA, bufB)) {
      this.db
        .prepare('UPDATE storefront_customer_codes SET attempts = attempts + 1 WHERE email = ?')
        .run(cleanEmail);
      return { ok: false, reason: 'invalid_code' };
    }
    this.db.prepare('DELETE FROM storefront_customer_codes WHERE email = ?').run(cleanEmail);
    return { ok: true, email: cleanEmail };
  }

  createCustomerSession(email, ttlMs = 7 * 24 * 60 * 60 * 1000) {
    const cleanEmail = String(email || '')
      .trim()
      .toLowerCase();
    if (!cleanEmail) throw new Error('Email is required.');
    const token = `ss_cust_${crypto.randomBytes(24).toString('hex')}`;
    const tokenHash = hashSecret(token);
    const now = Date.now();
    const expiresAt = now + Math.max(60_000, Number(ttlMs) || 7 * 86_400_000);
    this.db.prepare('DELETE FROM storefront_customer_sessions WHERE expires_at <= ?').run(now);
    this.db
      .prepare(
        `INSERT INTO storefront_customer_sessions (token_hash, email, created_at, expires_at)
         VALUES (?, ?, ?, ?)`,
      )
      .run(tokenHash, cleanEmail, new Date(now).toISOString(), expiresAt);
    return { token, email: cleanEmail, expiresAt: new Date(expiresAt).toISOString() };
  }

  findCustomerSession(token) {
    const clean = String(token || '').trim();
    if (!clean) return null;
    const tokenHash = hashSecret(clean);
    const row = this.db
      .prepare(`SELECT email, expires_at FROM storefront_customer_sessions WHERE token_hash = ?`)
      .get(tokenHash);
    if (!row) return null;
    if (Number(row.expires_at) <= Date.now()) {
      this.db
        .prepare('DELETE FROM storefront_customer_sessions WHERE token_hash = ?')
        .run(tokenHash);
      return null;
    }
    return { email: row.email, expiresAt: new Date(Number(row.expires_at)).toISOString() };
  }

  deleteCustomerSession(token) {
    const clean = String(token || '').trim();
    if (!clean) return false;
    const res = this.db
      .prepare('DELETE FROM storefront_customer_sessions WHERE token_hash = ?')
      .run(hashSecret(clean));
    return Number(res?.changes || 0) > 0;
  }

  // --------------------------------------------------------------------------
  // Back-in-Stock Alerts (Notify Me When Available)
  // --------------------------------------------------------------------------

  subscribeStockAlert({ sku, email, productName = null }) {
    const cleanSku = String(sku || '').trim();
    const cleanEmail = String(email || '')
      .trim()
      .toLowerCase();
    if (!cleanSku) throw new Error('SKU is required.');
    if (!cleanEmail || !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(cleanEmail)) {
      throw new Error('A valid email address is required.');
    }
    const cleanName = productName ? String(productName).trim().slice(0, 160) : null;
    const id = `stk_${crypto.randomBytes(6).toString('hex')}`;
    const now = new Date().toISOString();
    this.db
      .prepare(
        `INSERT INTO storefront_stock_alerts (id, sku, email, product_name, status, notified_at, created_at)
         VALUES (?, ?, ?, ?, 'waiting', NULL, ?)
         ON CONFLICT(sku, email) DO UPDATE SET
           product_name = COALESCE(excluded.product_name, storefront_stock_alerts.product_name),
           status = 'waiting',
           notified_at = NULL`,
      )
      .run(id, cleanSku, cleanEmail, cleanName, now);
    const row = this.db
      .prepare(
        `SELECT id, sku, email, product_name, status, notified_at, created_at
         FROM storefront_stock_alerts WHERE sku = ? AND email = ?`,
      )
      .get(cleanSku, cleanEmail);
    return {
      id: row.id,
      sku: row.sku,
      email: row.email,
      productName: row.product_name || null,
      status: row.status,
      notifiedAt: row.notified_at || null,
      createdAt: row.created_at,
    };
  }

  listStockAlerts({ sku = null, status = null, limit = 100 } = {}) {
    const safeLimit = Math.max(1, Math.min(500, Number(limit) || 100));
    const clauses = [];
    const params = [];
    if (sku) {
      clauses.push('sku = ?');
      params.push(String(sku).trim());
    }
    if (status) {
      clauses.push('status = ?');
      params.push(String(status).trim().toLowerCase());
    }
    const where = clauses.length > 0 ? `WHERE ${clauses.join(' AND ')}` : '';
    const rows = this.db
      .prepare(
        `SELECT id, sku, email, product_name, status, notified_at, created_at
         FROM storefront_stock_alerts ${where}
         ORDER BY created_at DESC LIMIT ?`,
      )
      .all(...params, safeLimit);
    return rows.map((row) => ({
      id: row.id,
      sku: row.sku,
      email: row.email,
      productName: row.product_name || null,
      status: row.status,
      notifiedAt: row.notified_at || null,
      createdAt: row.created_at,
    }));
  }

  claimWaitingStockAlertsForSku(sku) {
    const cleanSku = String(sku || '').trim();
    if (!cleanSku) return [];
    const now = new Date().toISOString();
    const claimed = [];
    this.db.exec('BEGIN IMMEDIATE');
    try {
      const rows = this.db
        .prepare(
          `SELECT id, sku, email, product_name, created_at
           FROM storefront_stock_alerts
           WHERE sku = ? AND status = 'waiting'`,
        )
        .all(cleanSku);
      if (rows.length > 0) {
        this.db
          .prepare(
            `UPDATE storefront_stock_alerts
             SET status = 'notified', notified_at = ?
             WHERE sku = ? AND status = 'waiting'`,
          )
          .run(now, cleanSku);
        for (const r of rows) {
          claimed.push({
            id: r.id,
            sku: r.sku,
            email: r.email,
            productName: r.product_name || null,
            status: 'notified',
            notifiedAt: now,
            createdAt: r.created_at,
          });
        }
      }
      this.db.exec('COMMIT');
    } catch (err) {
      try {
        this.db.exec('ROLLBACK');
      } catch {
        // Ignore rollback failure.
      }
      throw err;
    }
    return claimed;
  }

  // --------------------------------------------------------------------------
  // Shareable Payment / Checkout Links (`/pay/:slug`)
  // --------------------------------------------------------------------------

  _mapPaymentLinkRow(row) {
    if (!row) return null;
    let items = [];
    try {
      const parsed = JSON.parse(row.items_json || '[]');
      if (Array.isArray(parsed)) items = parsed;
    } catch {
      items = [];
    }
    return {
      id: row.id,
      slug: row.slug,
      title: row.title,
      description: row.description || null,
      items,
      couponCode: row.coupon_code || null,
      active: Boolean(row.active),
      viewsCount: Number(row.views_count || 0),
      maxUses: row.max_uses === null || row.max_uses === undefined ? null : Number(row.max_uses),
      usesCount: Number(row.uses_count || 0),
      expiresAt: row.expires_at || null,
      createdBy: row.created_by || null,
      createdAt: row.created_at,
    };
  }

  createPaymentLink({
    slug = null,
    title,
    description = null,
    items,
    couponCode = null,
    maxUses = null,
    expiresAt = null,
    createdBy = 'admin',
  }) {
    const cleanTitle = String(title || '')
      .trim()
      .slice(0, 140);
    if (!cleanTitle) throw new Error('Payment link title is required.');
    if (!Array.isArray(items) || items.length === 0 || items.length > 25) {
      throw new Error('Payment link requires between 1 and 25 line items.');
    }
    const cleanItems = items.map((it) => {
      const sku = String(it?.sku || '').trim();
      const qty = Number.parseInt(String(it?.quantity ?? 1), 10);
      if (!sku) throw new Error('Every payment link item must include a SKU.');
      if (!Number.isInteger(qty) || qty < 1 || qty > 1000) {
        throw new Error(`Invalid quantity for SKU ${sku}.`);
      }
      return { sku, quantity: qty };
    });
    const rawSlug = slug
      ? String(slug)
          .trim()
          .toLowerCase()
          .replace(/[^a-z0-9-]+/g, '-')
          .replace(/^-+|-+$/g, '')
      : `pl-${crypto.randomBytes(4).toString('hex')}`;
    if (!rawSlug || rawSlug.length < 3 || rawSlug.length > 64) {
      throw new Error('Payment link slug must be 3 to 64 alphanumeric/hyphen characters.');
    }
    const cleanCoupon = couponCode ? String(couponCode).trim().toUpperCase().slice(0, 64) : null;
    const parsedMaxUses =
      maxUses === null || maxUses === undefined || maxUses === ''
        ? null
        : Number.parseInt(String(maxUses), 10);
    if (parsedMaxUses !== null && (!Number.isInteger(parsedMaxUses) || parsedMaxUses < 1)) {
      throw new Error('maxUses must be a positive integer.');
    }
    let cleanExpiresAt = null;
    if (expiresAt) {
      const ms = Date.parse(String(expiresAt));
      if (!Number.isFinite(ms)) throw new Error('expiresAt must be a valid ISO-8601 timestamp.');
      cleanExpiresAt = new Date(ms).toISOString();
    }
    const id = `plk_${crypto.randomBytes(6).toString('hex')}`;
    const now = new Date().toISOString();
    this.db
      .prepare(
        `INSERT INTO storefront_payment_links (
           id, slug, title, description, items_json, coupon_code,
           active, views_count, max_uses, uses_count, expires_at, created_by, created_at
         ) VALUES (?, ?, ?, ?, ?, ?, 1, 0, ?, 0, ?, ?, ?)`,
      )
      .run(
        id,
        rawSlug,
        cleanTitle,
        description ? String(description).trim().slice(0, 400) : null,
        JSON.stringify(cleanItems),
        cleanCoupon,
        parsedMaxUses,
        cleanExpiresAt,
        String(createdBy || 'admin'),
        now,
      );
    return this.getPaymentLinkById(id);
  }

  listPaymentLinks({ limit = 100 } = {}) {
    const safeLimit = Math.max(1, Math.min(500, Number(limit) || 100));
    const rows = this.db
      .prepare(
        `SELECT * FROM storefront_payment_links
         ORDER BY created_at DESC LIMIT ?`,
      )
      .all(safeLimit);
    return rows.map((r) => this._mapPaymentLinkRow(r));
  }

  getPaymentLinkById(id) {
    const row = this.db
      .prepare('SELECT * FROM storefront_payment_links WHERE id = ?')
      .get(String(id || '').trim());
    return this._mapPaymentLinkRow(row);
  }

  getPaymentLinkBySlug(slug) {
    const clean = String(slug || '')
      .trim()
      .toLowerCase();
    if (!clean) return null;
    const row = this.db.prepare('SELECT * FROM storefront_payment_links WHERE slug = ?').get(clean);
    return this._mapPaymentLinkRow(row);
  }

  recordPaymentLinkView(slug) {
    const clean = String(slug || '')
      .trim()
      .toLowerCase();
    if (!clean) return;
    this.db
      .prepare('UPDATE storefront_payment_links SET views_count = views_count + 1 WHERE slug = ?')
      .run(clean);
  }

  recordPaymentLinkUse(slug) {
    const clean = String(slug || '')
      .trim()
      .toLowerCase();
    if (!clean) return;
    this.db
      .prepare('UPDATE storefront_payment_links SET uses_count = uses_count + 1 WHERE slug = ?')
      .run(clean);
  }

  deletePaymentLink(idOrSlug) {
    const clean = String(idOrSlug || '').trim();
    if (!clean) return false;
    const res = this.db
      .prepare('DELETE FROM storefront_payment_links WHERE id = ? OR slug = ?')
      .run(clean, clean.toLowerCase());
    return Number(res?.changes || 0) > 0;
  }

  // --------------------------------------------------------------------------
  // Product Categories / Collections Metadata
  // --------------------------------------------------------------------------

  setProductCategory(sku, category) {
    const cleanSku = String(sku || '').trim();
    const cleanCat = String(category || '')
      .trim()
      .slice(0, 80);
    if (!cleanSku) throw new Error('SKU is required.');
    if (!cleanCat) {
      this.db.prepare('DELETE FROM storefront_product_categories WHERE sku = ?').run(cleanSku);
      return null;
    }
    const now = new Date().toISOString();
    this.db
      .prepare(
        `INSERT INTO storefront_product_categories (sku, category, updated_at)
         VALUES (?, ?, ?)
         ON CONFLICT(sku) DO UPDATE SET
           category = excluded.category,
           updated_at = excluded.updated_at`,
      )
      .run(cleanSku, cleanCat, now);
    return { sku: cleanSku, category: cleanCat, updatedAt: now };
  }

  getProductCategoryMap() {
    const rows = this.db.prepare('SELECT sku, category FROM storefront_product_categories').all();
    const map = new Map();
    for (const r of rows) {
      map.set(r.sku, r.category);
    }
    return map;
  }

  // --------------------------------------------------------------------------
  // POS Cash Drawer Shifts & Exact-BigInt Z-Report Ledger
  // --------------------------------------------------------------------------

  _rowToPosShift(row) {
    if (!row) return null;
    return {
      id: row.id,
      registerId: row.register_id,
      cashier: row.cashier,
      status: row.status,
      currency: row.currency,
      openingFloat: row.opening_float,
      expectedCash: row.expected_cash ?? null,
      countedCash: row.counted_cash ?? null,
      cashVariance: row.cash_variance ?? null,
      zReport: safeJsonParse(row.z_report_json, null),
      zReportDigest: row.z_report_digest ?? null,
      notes: row.notes ?? null,
      openedAt: row.opened_at,
      closedAt: row.closed_at ?? null,
    };
  }

  _rowToPosShiftEvent(row) {
    if (!row) return null;
    return {
      id: row.id,
      shiftId: row.shift_id,
      type: row.type,
      orderId: row.order_id ?? null,
      orderNumber: row.order_number ?? null,
      paymentMethod: row.payment_method ?? null,
      amount: row.amount,
      taxAmount: row.tax_amount,
      cashDelta: row.cash_delta,
      note: row.note ?? null,
      actor: row.actor ?? null,
      createdAt: row.created_at,
    };
  }

  openPosShift({
    registerId = 'register-1',
    cashier = 'cashier',
    currency = 'USD',
    openingFloat = '0.00',
    notes = null,
  } = {}) {
    const cleanReg =
      String(registerId || 'register-1')
        .trim()
        .slice(0, 64) || 'register-1';
    const cleanCashier =
      String(cashier || 'cashier')
        .trim()
        .slice(0, 80) || 'cashier';
    const cleanCur =
      String(currency || 'USD')
        .trim()
        .toUpperCase()
        .slice(0, 8) || 'USD';
    const decimals = currencyMinorDecimals(cleanCur);
    const openingScaled = parseDecimalToScaled(String(openingFloat ?? '0'), 'openingFloat');
    if (openingScaled < 0n) {
      const err = new Error('openingFloat must be a non-negative decimal amount.');
      err.statusCode = 400;
      throw err;
    }
    const existing = this.getOpenPosShift(cleanReg);
    if (existing) {
      const err = new Error(
        `Register "${cleanReg}" already has an open shift (${existing.id}). Close it before opening a new shift.`,
      );
      err.statusCode = 409;
      throw err;
    }
    const id = `shift_${crypto.randomBytes(6).toString('hex')}`;
    const now = new Date().toISOString();
    const formattedFloat = formatScaledDecimal(openingScaled, decimals);
    const cleanNotes = notes ? String(notes).trim().slice(0, 500) : null;
    this.db
      .prepare(
        `INSERT INTO pos_shifts (
           id, register_id, cashier, status, currency, opening_float, expected_cash, notes, opened_at
         ) VALUES (?, ?, ?, 'open', ?, ?, ?, ?, ?)`,
      )
      .run(id, cleanReg, cleanCashier, cleanCur, formattedFloat, formattedFloat, cleanNotes, now);
    const shift = this.getPosShift(id);
    return {
      shift,
      events: [],
      zReport: computePosShiftZReport({ shift, events: [] }),
    };
  }

  getPosShift(shiftId) {
    const cleanId = String(shiftId || '').trim();
    if (!cleanId) return null;
    const row = this.db.prepare('SELECT * FROM pos_shifts WHERE id = ?').get(cleanId);
    return this._rowToPosShift(row);
  }

  getOpenPosShift(registerId = 'register-1') {
    const cleanReg = String(registerId || 'register-1').trim() || 'register-1';
    const row = this.db
      .prepare(
        `SELECT * FROM pos_shifts
         WHERE register_id = ? AND status = 'open'
         ORDER BY opened_at DESC
         LIMIT 1`,
      )
      .get(cleanReg);
    return this._rowToPosShift(row);
  }

  listPosShifts({ registerId = null, status = null, limit = 50 } = {}) {
    const clauses = [];
    const params = [];
    if (registerId && String(registerId).trim()) {
      clauses.push('register_id = ?');
      params.push(String(registerId).trim());
    }
    if (status && String(status).trim()) {
      clauses.push('status = ?');
      params.push(String(status).trim().toLowerCase());
    }
    const whereSql = clauses.length > 0 ? `WHERE ${clauses.join(' AND ')}` : '';
    const safeLimit = Math.max(1, Math.min(200, Number.parseInt(String(limit || 50), 10) || 50));
    params.push(safeLimit);
    const rows = this.db
      .prepare(`SELECT * FROM pos_shifts ${whereSql} ORDER BY opened_at DESC LIMIT ?`)
      .all(...params);
    return rows.map((r) => this._rowToPosShift(r));
  }

  listPosShiftEvents(shiftId) {
    const cleanId = String(shiftId || '').trim();
    if (!cleanId) return [];
    const rows = this.db
      .prepare('SELECT * FROM pos_shift_events WHERE shift_id = ? ORDER BY created_at ASC, id ASC')
      .all(cleanId);
    return rows.map((r) => this._rowToPosShiftEvent(r));
  }

  recordPosShiftEvent({
    shiftId,
    type,
    orderId = null,
    orderNumber = null,
    paymentMethod = null,
    amount = '0.00',
    taxAmount = '0.00',
    cashDelta = null,
    note = null,
    actor = null,
  } = {}) {
    const shift = this.getPosShift(shiftId);
    if (!shift) {
      const err = new Error(`POS shift not found: ${shiftId}`);
      err.statusCode = 404;
      throw err;
    }
    if (shift.status !== 'open') {
      const err = new Error(`POS shift ${shift.id} is already closed.`);
      err.statusCode = 409;
      throw err;
    }
    const cleanType = String(type || '')
      .trim()
      .toLowerCase();
    if (!['sale', 'cash_in', 'cash_out', 'refund'].includes(cleanType)) {
      const err = new Error('type must be one of: sale, cash_in, cash_out, refund.');
      err.statusCode = 400;
      throw err;
    }
    const decimals = currencyMinorDecimals(shift.currency);
    const amtScaled = parseDecimalToScaled(String(amount ?? '0'), 'amount');
    if (cleanType !== 'sale' && amtScaled <= 0n) {
      const err = new Error(`${cleanType} requires a positive decimal amount.`);
      err.statusCode = 400;
      throw err;
    }
    const taxScaled = parseDecimalToScaled(String(taxAmount ?? '0'), 'taxAmount');
    const cleanMethod = paymentMethod
      ? String(paymentMethod).trim().toLowerCase().slice(0, 40)
      : cleanType === 'cash_in' || cleanType === 'cash_out'
        ? 'cash'
        : null;

    let cashDeltaStr;
    if (cashDelta !== null && cashDelta !== undefined && String(cashDelta).trim() !== '') {
      const rawDelta = String(cashDelta).trim();
      const neg = rawDelta.startsWith('-');
      const magStr = neg || rawDelta.startsWith('+') ? rawDelta.slice(1) : rawDelta;
      const magScaled = parseDecimalToScaled(magStr, 'cashDelta');
      cashDeltaStr =
        neg && magScaled > 0n
          ? `-${formatScaledDecimal(magScaled, decimals)}`
          : formatScaledDecimal(magScaled, decimals);
    } else if (cleanType === 'cash_in') {
      cashDeltaStr = formatScaledDecimal(amtScaled, decimals);
    } else if (cleanType === 'cash_out' || cleanType === 'refund') {
      cashDeltaStr = `-${formatScaledDecimal(amtScaled, decimals)}`;
    } else if (cleanType === 'sale' && cleanMethod === 'cash') {
      cashDeltaStr = formatScaledDecimal(amtScaled, decimals);
    } else {
      cashDeltaStr = formatScaledDecimal(0n, decimals);
    }

    const id = `shiftev_${crypto.randomBytes(6).toString('hex')}`;
    const now = new Date().toISOString();
    this.db
      .prepare(
        `INSERT INTO pos_shift_events (
           id, shift_id, type, order_id, order_number, payment_method,
           amount, tax_amount, cash_delta, note, actor, created_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
      )
      .run(
        id,
        shift.id,
        cleanType,
        orderId ? String(orderId).trim().slice(0, 120) : null,
        orderNumber ? String(orderNumber).trim().slice(0, 120) : null,
        cleanMethod,
        formatScaledDecimal(amtScaled, decimals),
        formatScaledDecimal(taxScaled, decimals),
        cashDeltaStr,
        note ? String(note).trim().slice(0, 300) : null,
        actor ? String(actor).trim().slice(0, 80) : null,
        now,
      );

    // Keep expected_cash updated on the shift row for fast list views
    const events = this.listPosShiftEvents(shift.id);
    const liveReport = computePosShiftZReport({ shift, events });
    this.db
      .prepare('UPDATE pos_shifts SET expected_cash = ? WHERE id = ?')
      .run(liveReport.expectedCash, shift.id);

    const createdRow = this.db.prepare('SELECT * FROM pos_shift_events WHERE id = ?').get(id);
    return {
      event: this._rowToPosShiftEvent(createdRow),
      zReport: liveReport,
    };
  }

  getPosShiftZReport(shiftId) {
    const shift = this.getPosShift(shiftId);
    if (!shift) return null;
    const events = this.listPosShiftEvents(shift.id);
    const zReport =
      shift.status === 'closed' && shift.zReport
        ? shift.zReport
        : computePosShiftZReport({ shift, events });
    return { shift, events, zReport };
  }

  closePosShift(shiftId, { countedCash, notes = null } = {}) {
    const shift = this.getPosShift(shiftId);
    if (!shift) {
      const err = new Error(`POS shift not found: ${shiftId}`);
      err.statusCode = 404;
      throw err;
    }
    if (shift.status !== 'open') {
      const err = new Error(`POS shift ${shift.id} is already closed.`);
      err.statusCode = 409;
      throw err;
    }
    if (countedCash === null || countedCash === undefined || String(countedCash).trim() === '') {
      const err = new Error('countedCash is required to close a POS shift (exact decimal string).');
      err.statusCode = 400;
      throw err;
    }
    const decimals = currencyMinorDecimals(shift.currency);
    const countedScaled = parseDecimalToScaled(String(countedCash), 'countedCash');
    if (countedScaled < 0n) {
      const err = new Error('countedCash must be a non-negative decimal amount.');
      err.statusCode = 400;
      throw err;
    }
    const formattedCounted = formatScaledDecimal(countedScaled, decimals);
    const closedAt = new Date().toISOString();
    const events = this.listPosShiftEvents(shift.id);
    const closingShift = {
      ...shift,
      status: 'closed',
      countedCash: formattedCounted,
      closedAt,
    };
    const zReport = computePosShiftZReport({ shift: closingShift, events });
    const mergedNotes = notes ? String(notes).trim().slice(0, 500) : shift.notes;
    this.db
      .prepare(
        `UPDATE pos_shifts
         SET status = 'closed',
             expected_cash = ?,
             counted_cash = ?,
             cash_variance = ?,
             z_report_json = ?,
             z_report_digest = ?,
             notes = ?,
             closed_at = ?
         WHERE id = ?`,
      )
      .run(
        zReport.expectedCash,
        zReport.countedCash,
        zReport.cashVariance,
        JSON.stringify(zReport),
        zReport.zReportDigest,
        mergedNotes,
        closedAt,
        shift.id,
      );
    const updatedShift = this.getPosShift(shift.id);
    return { shift: updatedShift, events, zReport };
  }

  // --------------------------------------------------------------------------
  // POS Refunds Ledger (Exact BigInt + Tamper-Evident SHA-256 Digest)
  // --------------------------------------------------------------------------

  _rowToPosRefund(row) {
    if (!row) return null;
    return {
      id: row.id,
      orderId: row.order_id,
      orderNumber: row.order_number,
      shiftId: row.shift_id ?? null,
      registerId: row.register_id ?? null,
      refundMethod: row.refund_method,
      currency: row.currency,
      amount: row.amount,
      restocked: Boolean(row.restocked),
      items: safeJsonParse(row.items_json, []),
      reason: row.reason ?? null,
      cashier: row.cashier ?? null,
      refundDigest: row.refund_digest,
      createdAt: row.created_at,
    };
  }

  recordPosRefund({
    orderId,
    orderNumber,
    shiftId = null,
    registerId = null,
    refundMethod = 'cash',
    currency = 'USD',
    amount,
    restocked = true,
    items = [],
    reason = null,
    cashier = 'operator',
  } = {}) {
    const cleanCur = String(currency || 'USD')
      .trim()
      .toUpperCase();
    const decimals = currencyMinorDecimals(cleanCur);
    const amtScaled = parseDecimalToScaled(String(amount ?? ''), 'amount');
    if (amtScaled <= 0n) {
      const err = new Error('Refund amount must be a positive exact decimal.');
      err.statusCode = 400;
      throw err;
    }
    const formattedAmt = formatScaledDecimal(amtScaled, decimals);
    const id = `posref_${crypto.randomBytes(6).toString('hex')}`;
    const createdAt = new Date().toISOString();
    const cleanMethod = String(refundMethod || 'cash')
      .trim()
      .toLowerCase();
    const cleanItems = Array.isArray(items)
      ? items.map((it) => ({
          sku: String(it.sku || '').trim(),
          name: String(it.name || it.sku || '').trim(),
          quantity: Math.max(1, Number.parseInt(String(it.quantity || 1), 10) || 1),
        }))
      : [];
    const payloadForDigest = {
      id,
      orderId: String(orderId),
      orderNumber: String(orderNumber || orderId),
      refundMethod: cleanMethod,
      currency: cleanCur,
      amount: formattedAmt,
      restocked: Boolean(restocked),
      items: cleanItems,
      createdAt,
    };
    const refundDigest = `sha256:${crypto
      .createHash('sha256')
      .update(JSON.stringify(payloadForDigest))
      .digest('hex')}`;

    this.db
      .prepare(
        `INSERT INTO pos_refunds (
           id, order_id, order_number, shift_id, register_id, refund_method,
           currency, amount, restocked, items_json, reason, cashier, refund_digest, created_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
      )
      .run(
        id,
        String(orderId),
        String(orderNumber || orderId),
        shiftId ? String(shiftId) : null,
        registerId ? String(registerId) : null,
        cleanMethod,
        cleanCur,
        formattedAmt,
        restocked ? 1 : 0,
        JSON.stringify(cleanItems),
        reason ? String(reason).trim().slice(0, 300) : null,
        cashier ? String(cashier).trim().slice(0, 80) : null,
        refundDigest,
        createdAt,
      );
    return this.getPosRefund(id);
  }

  getPosRefund(id) {
    const clean = String(id || '').trim();
    if (!clean) return null;
    const row = this.db.prepare('SELECT * FROM pos_refunds WHERE id = ?').get(clean);
    return this._rowToPosRefund(row);
  }

  listPosRefunds({ orderId = null, shiftId = null, limit = 50 } = {}) {
    const clauses = [];
    const params = [];
    if (orderId) {
      clauses.push('(order_id = ? OR order_number = ?)');
      params.push(String(orderId).trim(), String(orderId).trim());
    }
    if (shiftId) {
      clauses.push('shift_id = ?');
      params.push(String(shiftId).trim());
    }
    const whereSql = clauses.length > 0 ? `WHERE ${clauses.join(' AND ')}` : '';
    const safeLimit = Math.max(1, Math.min(200, Number.parseInt(String(limit || 50), 10) || 50));
    params.push(safeLimit);
    const rows = this.db
      .prepare(`SELECT * FROM pos_refunds ${whereSql} ORDER BY created_at DESC LIMIT ?`)
      .all(...params);
    return rows.map((r) => this._rowToPosRefund(r));
  }

  sumPosRefundsForOrderScaled(orderId) {
    const rows = this.db
      .prepare('SELECT amount FROM pos_refunds WHERE order_id = ?')
      .all(String(orderId || '').trim());
    let total = 0n;
    for (const r of rows) {
      total += parseDecimalToScaled(String(r.amount || '0'), 'refundAmount');
    }
    return total;
  }

  /**
   * Sum previously restocked POS refund item quantities per SKU for an order,
   * preventing repeated partial refunds from over-restocking inventory.
   */
  sumRestockedPosRefundQtyBySku(orderId) {
    const rows = this.db
      .prepare('SELECT items_json FROM pos_refunds WHERE order_id = ? AND restocked = 1')
      .all(String(orderId || '').trim());
    const bySku = new Map();
    for (const r of rows) {
      const items = safeJsonParse(r.items_json, []);
      if (!Array.isArray(items)) continue;
      for (const it of items) {
        const sku = String(it?.sku || '').trim();
        const qty = Number.parseInt(String(it?.quantity || 0), 10) || 0;
        if (!sku || qty <= 0) continue;
        bySku.set(sku, (bySku.get(sku) || 0) + qty);
      }
    }
    return bySku;
  }

  // --------------------------------------------------------------------------
  // Omnichannel Click-and-Collect (BOPIS) In-Store Pickups
  // --------------------------------------------------------------------------

  _rowToStorefrontPickup(row) {
    if (!row) return null;
    return {
      id: row.id,
      orderId: row.order_id,
      orderNumber: row.order_number,
      pickupCode: row.pickup_code,
      pickupQrPayload: `STATESET-PICKUP:${row.order_number}:${row.pickup_code}`,
      customerEmail: row.customer_email,
      customerName: row.customer_name ?? null,
      locationNote: row.location_note ?? null,
      status: row.status,
      readyAt: row.ready_at,
      pickedUpAt: row.picked_up_at ?? null,
      pickedUpBy: row.picked_up_by ?? null,
    };
  }

  createStorefrontPickup({
    orderId,
    orderNumber,
    customerEmail,
    customerName = null,
    locationNote = null,
  } = {}) {
    const cleanOrderId = String(orderId || '').trim();
    const cleanOrderNum = String(orderNumber || cleanOrderId).trim();
    const cleanEmail = String(customerEmail || '')
      .trim()
      .toLowerCase();
    if (!cleanOrderId || !cleanEmail) {
      throw new Error('orderId and customerEmail are required to create a pickup record.');
    }
    const id = `pk_${crypto.randomBytes(6).toString('hex')}`;
    const alphabet = 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789';
    const bytes = crypto.randomBytes(6);
    let codeChars = '';
    for (let i = 0; i < 6; i++) {
      codeChars += alphabet[bytes[i] % alphabet.length];
    }
    const pickupCode = `PK-${codeChars}`;
    const now = new Date().toISOString();
    this.db
      .prepare(
        `INSERT INTO storefront_pickups (
           id, order_id, order_number, pickup_code, customer_email,
           customer_name, location_note, status, ready_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, 'ready', ?)`,
      )
      .run(
        id,
        cleanOrderId,
        cleanOrderNum,
        pickupCode,
        cleanEmail,
        customerName ? String(customerName).trim().slice(0, 120) : null,
        locationNote ? String(locationNote).trim().slice(0, 200) : null,
        now,
      );
    return this.getStorefrontPickupByOrder(cleanOrderId);
  }

  getStorefrontPickupByOrder(idOrOrderRef) {
    const clean = String(idOrOrderRef || '').trim();
    if (!clean) return null;
    const row = this.db
      .prepare(
        'SELECT * FROM storefront_pickups WHERE id = ? OR order_id = ? OR order_number = ? LIMIT 1',
      )
      .get(clean, clean, clean);
    return this._rowToStorefrontPickup(row);
  }

  listStorefrontPickups({ status = null, limit = 50 } = {}) {
    const clauses = [];
    const params = [];
    if (status && String(status).trim()) {
      clauses.push('status = ?');
      params.push(String(status).trim().toLowerCase());
    }
    const whereSql = clauses.length > 0 ? `WHERE ${clauses.join(' AND ')}` : '';
    const safeLimit = Math.max(1, Math.min(200, Number.parseInt(String(limit || 50), 10) || 50));
    params.push(safeLimit);
    const rows = this.db
      .prepare(`SELECT * FROM storefront_pickups ${whereSql} ORDER BY ready_at DESC LIMIT ?`)
      .all(...params);
    return rows.map((r) => this._rowToStorefrontPickup(r));
  }

  completeStorefrontPickup(idOrOrderRef, { pickupCode, actor = 'operator' } = {}) {
    const pickup = this.getStorefrontPickupByOrder(idOrOrderRef);
    if (!pickup) {
      const err = new Error(`In-store pickup not found for: ${idOrOrderRef}`);
      err.statusCode = 404;
      throw err;
    }
    if (pickup.status !== 'ready') {
      const err = new Error(`Pickup for ${pickup.orderNumber} is already ${pickup.status}.`);
      err.statusCode = 409;
      throw err;
    }
    // Accept either raw pickup code ("PK-XXXXXX") or scanned QR payload ("STATESET-PICKUP:<orderRef>:<code")
    let supplied = String(pickupCode || '')
      .trim()
      .toUpperCase();
    if (supplied.startsWith('STATESET-PICKUP:')) {
      const parts = supplied.split(':');
      supplied = parts[parts.length - 1] || '';
    }
    const expected = String(pickup.pickupCode || '').toUpperCase();
    const bufA = Buffer.from(supplied, 'utf8');
    const bufB = Buffer.from(expected, 'utf8');
    if (bufA.length === 0 || bufA.length !== bufB.length || !crypto.timingSafeEqual(bufA, bufB)) {
      const err = new Error('Invalid pickup verification code.');
      err.statusCode = 403;
      throw err;
    }
    const now = new Date().toISOString();
    this.db
      .prepare(
        `UPDATE storefront_pickups
         SET status = 'picked_up', picked_up_at = ?, picked_up_by = ?
         WHERE id = ?`,
      )
      .run(
        now,
        String(actor || 'operator')
          .trim()
          .slice(0, 80),
        pickup.id,
      );
    return this.getStorefrontPickupByOrder(pickup.id);
  }

  // --------------------------------------------------------------------------
  // Multi-Location Retail Stores, Per-Location Inventory & Stock Transfers
  // --------------------------------------------------------------------------

  _rowToStoreLocation(row) {
    if (!row) return null;
    return {
      id: row.id,
      code: row.code,
      name: row.name,
      type: row.type,
      address: row.address ?? null,
      countryCode: row.country_code ?? null,
      currency: row.currency,
      pickupEnabled: Boolean(row.pickup_enabled),
      active: Boolean(row.active),
      createdAt: row.created_at,
      updatedAt: row.updated_at,
    };
  }

  _rowToStockTransfer(row) {
    if (!row) return null;
    return {
      id: row.id,
      fromLocationId: row.from_location_id,
      toLocationId: row.to_location_id,
      status: row.status,
      items: safeJsonParse(row.items_json, []),
      referenceNote: row.reference_note ?? null,
      createdBy: row.created_by ?? null,
      receivedBy: row.received_by ?? null,
      createdAt: row.created_at,
      receivedAt: row.received_at ?? null,
    };
  }

  createStoreLocation({
    code,
    name,
    type = 'retail',
    address = null,
    countryCode = null,
    currency = 'USD',
    pickupEnabled = true,
  } = {}) {
    const cleanCode = String(code || '')
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9_-]/g, '-')
      .slice(0, 48);
    const cleanName = String(name || '')
      .trim()
      .slice(0, 120);
    if (!cleanCode || !cleanName) {
      const err = new Error('Location code and name are required.');
      err.statusCode = 400;
      throw err;
    }
    const cleanType = ['retail', 'warehouse', 'popup'].includes(String(type).toLowerCase())
      ? String(type).toLowerCase()
      : 'retail';
    const existing = this.db
      .prepare('SELECT id FROM store_locations WHERE code = ?')
      .get(cleanCode);
    if (existing) {
      const err = new Error(`Location code "${cleanCode}" already exists.`);
      err.statusCode = 409;
      throw err;
    }
    const id = `loc_${crypto.randomBytes(6).toString('hex')}`;
    const now = new Date().toISOString();
    this.db
      .prepare(
        `INSERT INTO store_locations (
           id, code, name, type, address, country_code, currency, pickup_enabled, active, created_at, updated_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, 1, ?, ?)`,
      )
      .run(
        id,
        cleanCode,
        cleanName,
        cleanType,
        address ? String(address).trim().slice(0, 300) : null,
        countryCode ? String(countryCode).trim().toUpperCase().slice(0, 2) : null,
        String(currency || 'USD')
          .trim()
          .toUpperCase()
          .slice(0, 8),
        pickupEnabled ? 1 : 0,
        now,
        now,
      );
    return this.getStoreLocation(id);
  }

  getStoreLocation(idOrCode) {
    const clean = String(idOrCode || '').trim();
    if (!clean) return null;
    const row = this.db
      .prepare('SELECT * FROM store_locations WHERE id = ? OR code = ? LIMIT 1')
      .get(clean, clean.toLowerCase());
    return this._rowToStoreLocation(row);
  }

  listStoreLocations({ activeOnly = false, pickupOnly = false } = {}) {
    const clauses = [];
    if (activeOnly) clauses.push('active = 1');
    if (pickupOnly) clauses.push('pickup_enabled = 1 AND active = 1');
    const whereSql = clauses.length > 0 ? `WHERE ${clauses.join(' AND ')}` : '';
    const rows = this.db
      .prepare(`SELECT * FROM store_locations ${whereSql} ORDER BY created_at ASC`)
      .all();
    return rows.map((r) => this._rowToStoreLocation(r));
  }

  setLocationInventory(
    locationIdOrCode,
    { sku, quantity = null, delta = null, reorderPoint = null } = {},
  ) {
    const loc = this.getStoreLocation(locationIdOrCode);
    if (!loc) {
      const err = new Error(`Store location not found: ${locationIdOrCode}`);
      err.statusCode = 404;
      throw err;
    }
    const cleanSku = String(sku || '').trim();
    if (!cleanSku) {
      const err = new Error('sku is required.');
      err.statusCode = 400;
      throw err;
    }
    const existing = this.db
      .prepare(
        'SELECT quantity, reorder_point FROM location_inventory WHERE location_id = ? AND sku = ?',
      )
      .get(loc.id, cleanSku);
    const prevQty = existing ? Number(existing.quantity) : 0;
    const prevReorder = existing ? Number(existing.reorder_point) : 0;
    let nextQty = prevQty;
    if (quantity !== null && quantity !== undefined) {
      nextQty = Number.parseInt(String(quantity), 10);
    } else if (delta !== null && delta !== undefined) {
      nextQty = prevQty + Number.parseInt(String(delta), 10);
    } else {
      const err = new Error('Either quantity or delta is required.');
      err.statusCode = 400;
      throw err;
    }
    if (!Number.isInteger(nextQty) || nextQty < 0) {
      const err = new Error('Resulting location inventory quantity cannot be negative.');
      err.statusCode = 400;
      throw err;
    }
    const nextReorder =
      reorderPoint !== null && reorderPoint !== undefined
        ? Math.max(0, Number.parseInt(String(reorderPoint), 10) || 0)
        : prevReorder;
    const now = new Date().toISOString();
    this.db
      .prepare(
        `INSERT INTO location_inventory (location_id, sku, quantity, reorder_point, updated_at)
         VALUES (?, ?, ?, ?, ?)
         ON CONFLICT(location_id, sku) DO UPDATE SET
           quantity = excluded.quantity,
           reorder_point = excluded.reorder_point,
           updated_at = excluded.updated_at`,
      )
      .run(loc.id, cleanSku, nextQty, nextReorder, now);
    return {
      locationId: loc.id,
      locationCode: loc.code,
      sku: cleanSku,
      quantity: nextQty,
      reorderPoint: nextReorder,
      lowStock: nextReorder > 0 && nextQty <= nextReorder,
      updatedAt: now,
    };
  }

  listLocationInventory(locationIdOrCode) {
    const loc = this.getStoreLocation(locationIdOrCode);
    if (!loc) return null;
    const rows = this.db
      .prepare('SELECT * FROM location_inventory WHERE location_id = ? ORDER BY sku ASC')
      .all(loc.id);
    return {
      location: loc,
      items: rows.map((r) => ({
        locationId: loc.id,
        locationCode: loc.code,
        sku: r.sku,
        quantity: Number(r.quantity),
        reorderPoint: Number(r.reorder_point),
        lowStock: Number(r.reorder_point) > 0 && Number(r.quantity) <= Number(r.reorder_point),
        updatedAt: r.updated_at,
      })),
    };
  }

  createStockTransfer({
    fromLocation,
    toLocation,
    items = [],
    referenceNote = null,
    actor = 'operator',
  } = {}) {
    const fromLoc = this.getStoreLocation(fromLocation);
    const toLoc = this.getStoreLocation(toLocation);
    if (!fromLoc) {
      const err = new Error(`Source location not found: ${fromLocation}`);
      err.statusCode = 404;
      throw err;
    }
    if (!toLoc) {
      const err = new Error(`Destination location not found: ${toLocation}`);
      err.statusCode = 404;
      throw err;
    }
    if (fromLoc.id === toLoc.id) {
      const err = new Error('Source and destination locations must be different.');
      err.statusCode = 400;
      throw err;
    }
    if (!Array.isArray(items) || items.length === 0) {
      const err = new Error('Transfer requires at least one { sku, quantity } item.');
      err.statusCode = 400;
      throw err;
    }
    const normalized = items.map((it) => {
      const sku = String(it?.sku || '').trim();
      const qty = Number.parseInt(String(it?.quantity ?? 0), 10);
      if (!sku || !Number.isInteger(qty) || qty <= 0) {
        const err = new Error(`Invalid transfer item for SKU "${sku}" (quantity must be > 0).`);
        err.statusCode = 400;
        throw err;
      }
      return { sku, quantity: qty };
    });

    const id = `xfr_${crypto.randomBytes(6).toString('hex')}`;
    const now = new Date().toISOString();

    this.db.exec('BEGIN IMMEDIATE');
    try {
      for (const item of normalized) {
        const row = this.db
          .prepare('SELECT quantity FROM location_inventory WHERE location_id = ? AND sku = ?')
          .get(fromLoc.id, item.sku);
        const avail = row ? Number(row.quantity) : 0;
        if (avail < item.quantity) {
          const err = new Error(
            `Insufficient stock at ${fromLoc.code} for ${item.sku}: requested ${item.quantity}, available ${avail}.`,
          );
          err.statusCode = 409;
          throw err;
        }
      }
      for (const item of normalized) {
        this.db
          .prepare(
            'UPDATE location_inventory SET quantity = quantity - ?, updated_at = ? WHERE location_id = ? AND sku = ?',
          )
          .run(item.quantity, now, fromLoc.id, item.sku);
      }
      this.db
        .prepare(
          `INSERT INTO stock_transfers (
             id, from_location_id, to_location_id, status, items_json, reference_note, created_by, created_at
           ) VALUES (?, ?, ?, 'in_transit', ?, ?, ?, ?)`,
        )
        .run(
          id,
          fromLoc.id,
          toLoc.id,
          JSON.stringify(normalized),
          referenceNote ? String(referenceNote).trim().slice(0, 300) : null,
          String(actor || 'operator')
            .trim()
            .slice(0, 80),
          now,
        );
      this.db.exec('COMMIT');
    } catch (err) {
      this.db.exec('ROLLBACK');
      throw err;
    }
    return this.getStockTransfer(id);
  }

  getStockTransfer(id) {
    const row = this.db
      .prepare('SELECT * FROM stock_transfers WHERE id = ?')
      .get(String(id || '').trim());
    return this._rowToStockTransfer(row);
  }

  listStockTransfers({ status = null, limit = 50 } = {}) {
    const clauses = [];
    const params = [];
    if (status && String(status).trim()) {
      clauses.push('status = ?');
      params.push(String(status).trim().toLowerCase());
    }
    const whereSql = clauses.length > 0 ? `WHERE ${clauses.join(' AND ')}` : '';
    const safeLimit = Math.max(1, Math.min(200, Number.parseInt(String(limit || 50), 10) || 50));
    params.push(safeLimit);
    const rows = this.db
      .prepare(`SELECT * FROM stock_transfers ${whereSql} ORDER BY created_at DESC LIMIT ?`)
      .all(...params);
    return rows.map((r) => this._rowToStockTransfer(r));
  }

  receiveStockTransfer(id, { actor = 'operator' } = {}) {
    const xfr = this.getStockTransfer(id);
    if (!xfr) {
      const err = new Error(`Stock transfer not found: ${id}`);
      err.statusCode = 404;
      throw err;
    }
    if (xfr.status !== 'in_transit') {
      const err = new Error(`Stock transfer ${xfr.id} is already ${xfr.status}.`);
      err.statusCode = 409;
      throw err;
    }
    const now = new Date().toISOString();
    this.db.exec('BEGIN IMMEDIATE');
    try {
      for (const item of xfr.items) {
        this.db
          .prepare(
            `INSERT INTO location_inventory (location_id, sku, quantity, reorder_point, updated_at)
             VALUES (?, ?, ?, 0, ?)
             ON CONFLICT(location_id, sku) DO UPDATE SET
               quantity = quantity + excluded.quantity,
               updated_at = excluded.updated_at`,
          )
          .run(xfr.toLocationId, item.sku, item.quantity, now);
      }
      this.db
        .prepare(
          `UPDATE stock_transfers
           SET status = 'received', received_by = ?, received_at = ?
           WHERE id = ?`,
        )
        .run(
          String(actor || 'operator')
            .trim()
            .slice(0, 80),
          now,
          xfr.id,
        );
      this.db.exec('COMMIT');
    } catch (err) {
      this.db.exec('ROLLBACK');
      throw err;
    }
    return this.getStockTransfer(xfr.id);
  }

  cancelStockTransfer(id, { actor = 'operator' } = {}) {
    const xfr = this.getStockTransfer(id);
    if (!xfr) {
      const err = new Error(`Stock transfer not found: ${id}`);
      err.statusCode = 404;
      throw err;
    }
    if (xfr.status !== 'in_transit') {
      const err = new Error(
        `Stock transfer ${xfr.id} cannot be cancelled (status: ${xfr.status}).`,
      );
      err.statusCode = 409;
      throw err;
    }
    const now = new Date().toISOString();
    this.db.exec('BEGIN IMMEDIATE');
    try {
      for (const item of xfr.items) {
        this.db
          .prepare(
            `INSERT INTO location_inventory (location_id, sku, quantity, reorder_point, updated_at)
             VALUES (?, ?, ?, 0, ?)
             ON CONFLICT(location_id, sku) DO UPDATE SET
               quantity = quantity + excluded.quantity,
               updated_at = excluded.updated_at`,
          )
          .run(xfr.fromLocationId, item.sku, item.quantity, now);
      }
      this.db
        .prepare(
          `UPDATE stock_transfers
           SET status = 'cancelled', received_by = ?, received_at = ?
           WHERE id = ?`,
        )
        .run(
          String(actor || 'operator')
            .trim()
            .slice(0, 80),
          now,
          xfr.id,
        );
      this.db.exec('COMMIT');
    } catch (err) {
      this.db.exec('ROLLBACK');
      throw err;
    }
    return this.getStockTransfer(xfr.id);
  }

  // --------------------------------------------------------------------------
  // B2B Wholesale Price Tiers & Net-Terms Quotes / Purchase Orders
  // --------------------------------------------------------------------------

  _rowToB2bTier(row) {
    if (!row) return null;
    return {
      id: row.id,
      sku: row.sku ?? null,
      minQty: Number(row.min_qty),
      discountBps: Number(row.discount_bps),
      label: row.label ?? null,
      createdAt: row.created_at,
    };
  }

  _rowToB2bQuote(row) {
    if (!row) return null;
    return {
      id: row.id,
      quoteNumber: row.quote_number,
      companyName: row.company_name,
      contactEmail: row.contact_email,
      buyerTaxId: row.buyer_tax_id ?? null,
      buyerCountry: row.buyer_country ?? null,
      poNumber: row.po_number ?? null,
      paymentTerms: row.payment_terms,
      dueDate: row.due_date ?? null,
      currency: row.currency,
      status: row.status,
      subtotal: row.subtotal,
      volumeDiscount: row.volume_discount,
      taxAmount: row.tax_amount,
      total: row.total,
      reverseChargeApplied: Boolean(row.reverse_charge_applied),
      items: safeJsonParse(row.items_json, []),
      quoteDigest: row.quote_digest,
      convertedOrderId: row.converted_order_id ?? null,
      convertedOrderNumber: row.converted_order_number ?? null,
      notes: row.notes ?? null,
      createdAt: row.created_at,
      updatedAt: row.updated_at,
    };
  }

  createB2bPriceTier({ sku = null, minQty, discountBps, label = null } = {}) {
    const qty = Number.parseInt(String(minQty ?? 0), 10);
    const bps = Number.parseInt(String(discountBps ?? 0), 10);
    if (!Number.isInteger(qty) || qty < 1) {
      const err = new Error('minQty must be a positive integer.');
      err.statusCode = 400;
      throw err;
    }
    if (!Number.isInteger(bps) || bps < 1 || bps > 9000) {
      const err = new Error('discountBps must be an integer between 1 and 9000 (0.01%..90%).');
      err.statusCode = 400;
      throw err;
    }
    const id = `tier_${crypto.randomBytes(6).toString('hex')}`;
    const now = new Date().toISOString();
    const cleanSku = sku && String(sku).trim() ? String(sku).trim().slice(0, 80) : null;
    const cleanLabel =
      label && String(label).trim()
        ? String(label).trim().slice(0, 80)
        : `${qty}+ units (${(bps / 100).toFixed(bps % 100 === 0 ? 0 : 2)}% off)`;
    this.db
      .prepare(
        `INSERT INTO b2b_price_tiers (id, sku, min_qty, discount_bps, label, created_at)
         VALUES (?, ?, ?, ?, ?, ?)`,
      )
      .run(id, cleanSku, qty, bps, cleanLabel, now);
    const row = this.db.prepare('SELECT * FROM b2b_price_tiers WHERE id = ?').get(id);
    return this._rowToB2bTier(row);
  }

  listB2bPriceTiers() {
    const rows = this.db
      .prepare('SELECT * FROM b2b_price_tiers ORDER BY sku IS NOT NULL, min_qty ASC')
      .all();
    return rows.map((r) => this._rowToB2bTier(r));
  }

  deleteB2bPriceTier(id) {
    const res = this.db
      .prepare('DELETE FROM b2b_price_tiers WHERE id = ?')
      .run(String(id || '').trim());
    return Number(res?.changes || 0) > 0;
  }

  createB2bQuote({
    companyName,
    contactEmail,
    buyerTaxId = null,
    buyerCountry = null,
    poNumber = null,
    computedQuote,
    notes = null,
  } = {}) {
    const cleanCompany = String(companyName || '')
      .trim()
      .slice(0, 140);
    const cleanEmail = String(contactEmail || '')
      .trim()
      .toLowerCase();
    if (!cleanCompany || !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(cleanEmail)) {
      const err = new Error('companyName and a valid contactEmail are required.');
      err.statusCode = 400;
      throw err;
    }
    const id = `b2bq_${crypto.randomBytes(6).toString('hex')}`;
    const quoteNumber = `QT-${crypto.randomBytes(3).toString('hex').toUpperCase()}`;
    const now = new Date().toISOString();
    this.db
      .prepare(
        `INSERT INTO b2b_quotes (
           id, quote_number, company_name, contact_email, buyer_tax_id, buyer_country, po_number,
           payment_terms, due_date, currency, status, subtotal, volume_discount, tax_amount, total,
           reverse_charge_applied, items_json, quote_digest, notes, created_at, updated_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'pending', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
      )
      .run(
        id,
        quoteNumber,
        cleanCompany,
        cleanEmail,
        buyerTaxId ? String(buyerTaxId).trim().toUpperCase().slice(0, 64) : null,
        buyerCountry ? String(buyerCountry).trim().toUpperCase().slice(0, 2) : null,
        poNumber ? String(poNumber).trim().slice(0, 64) : null,
        computedQuote.paymentTerms,
        computedQuote.dueDate,
        computedQuote.currency,
        computedQuote.subtotal,
        computedQuote.volumeDiscount,
        computedQuote.taxAmount,
        computedQuote.total,
        computedQuote.reverseChargeApplied ? 1 : 0,
        JSON.stringify(computedQuote.items),
        computedQuote.quoteDigest,
        notes ? String(notes).trim().slice(0, 500) : null,
        now,
        now,
      );
    return this.getB2bQuote(id);
  }

  getB2bQuote(idOrNumber) {
    const clean = String(idOrNumber || '').trim();
    if (!clean) return null;
    const row = this.db
      .prepare('SELECT * FROM b2b_quotes WHERE id = ? OR quote_number = ? LIMIT 1')
      .get(clean, clean.toUpperCase());
    return this._rowToB2bQuote(row);
  }

  listB2bQuotes({ status = null, limit = 50 } = {}) {
    const clauses = [];
    const params = [];
    if (status && String(status).trim()) {
      clauses.push('status = ?');
      params.push(String(status).trim().toLowerCase());
    }
    const whereSql = clauses.length > 0 ? `WHERE ${clauses.join(' AND ')}` : '';
    const safeLimit = Math.max(1, Math.min(200, Number.parseInt(String(limit || 50), 10) || 50));
    params.push(safeLimit);
    const rows = this.db
      .prepare(`SELECT * FROM b2b_quotes ${whereSql} ORDER BY created_at DESC LIMIT ?`)
      .all(...params);
    return rows.map((r) => this._rowToB2bQuote(r));
  }

  updateB2bQuoteStatus(idOrNumber, nextStatus) {
    const q = this.getB2bQuote(idOrNumber);
    if (!q) {
      const err = new Error(`B2B quote not found: ${idOrNumber}`);
      err.statusCode = 404;
      throw err;
    }
    if (q.status === 'converted') {
      const err = new Error(
        `B2B quote ${q.quoteNumber} is already converted to order ${q.convertedOrderNumber}.`,
      );
      err.statusCode = 409;
      throw err;
    }
    const cleanStatus = String(nextStatus || '').toLowerCase();
    if (!['pending', 'approved', 'rejected'].includes(cleanStatus)) {
      const err = new Error('status must be pending, approved, or rejected.');
      err.statusCode = 400;
      throw err;
    }
    const now = new Date().toISOString();
    this.db
      .prepare('UPDATE b2b_quotes SET status = ?, updated_at = ? WHERE id = ?')
      .run(cleanStatus, now, q.id);
    return this.getB2bQuote(q.id);
  }

  markB2bQuoteConverted(idOrNumber, { orderId, orderNumber }) {
    const q = this.getB2bQuote(idOrNumber);
    if (!q) return null;
    const now = new Date().toISOString();
    this.db
      .prepare(
        `UPDATE b2b_quotes
         SET status = 'converted', converted_order_id = ?, converted_order_number = ?, updated_at = ?
         WHERE id = ?`,
      )
      .run(String(orderId), String(orderNumber || orderId), now, q.id);
    return this.getB2bQuote(q.id);
  }

  backupToFile(destPath) {
    const resolved = path.resolve(destPath);
    fs.mkdirSync(path.dirname(resolved), { recursive: true, mode: 0o700 });
    if (fs.existsSync(resolved)) {
      fs.unlinkSync(resolved);
    }
    const escaped = resolved.replace(/'/g, "''");
    this.db.exec(`VACUUM INTO '${escaped}'`);
    try {
      fs.chmodSync(resolved, 0o600);
    } catch {
      // Ignore platforms that do not support POSIX chmod.
    }
    const stats = fs.statSync(resolved);
    return { path: resolved, bytes: stats.size };
  }

  close() {
    this.db.close();
  }
}
