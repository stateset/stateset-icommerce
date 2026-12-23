/**
 * Superlogical Rex terminal & block protocol primitives for StateSet iCommerce.
 *
 * Implements:
 *   - OSC 7501 Program Status Protocol (v0.4)
 *   - OSC 7577 Program Resume Protocol (v0.6)
 *   - Rex environment detection & safe CLI invocation (`rex`)
 *
 * Protocol specifications:
 *   - https://www.superlogical.com/rex/docs/build/program-status
 *   - https://www.superlogical.com/rex/docs/build/program-resume
 */

import crypto from 'node:crypto';
import os from 'node:os';
import path from 'node:path';
import { execFile, execFileSync } from 'node:child_process';
import { promisify } from 'node:util';

const execFileAsync = promisify(execFile);

const ESC = '\x1b';
const ST = '\x1b\\';

// ---------------------------------------------------------------------------
// OSC 7501 — Program Status Protocol (v0.4)
// ---------------------------------------------------------------------------

export const OSC_7501_MAX_BYTES = 4096;
export const OSC_7501_MAX_ID_BYTES = 128;
export const OSC_7501_MAX_ID_DEPTH = 8;
export const OSC_7501_MAX_TITLE_BYTES = 192;
export const OSC_7501_MAX_MSG_BYTES = 2048;

export const OSC_7501_STATES = Object.freeze([
  'idle',
  'working',
  'done',
  'blocked',
  'error',
  'clear',
]);

export const OSC_7501_BLOCKED_KINDS = Object.freeze(['permission', 'question', 'auth']);

const SEGMENT_RE = /^[A-Za-z0-9_.+-]{1,32}$/;
const APP_RE = /^[A-Za-z0-9_.+-]{1,32}$/;

// Control characters forbidden by OSC 7501 in title and msg:
// C0 (U+0000-U+001F), DEL (U+007F), and C1 (U+0080-U+009F).
// eslint-disable-next-line no-control-regex
const CONTROL_CHARS_RE = /[\u0000-\u001f\u007f-\u009f]+/g;

/**
 * Truncate a UTF-8 string so its encoded byte length does not exceed `maxBytes`
 * without splitting multi-byte UTF-8 code points or surrogate pairs.
 *
 * @param {string} value
 * @param {number} maxBytes
 * @returns {string}
 */
export function truncateUtf8Bytes(value, maxBytes) {
  const str = String(value ?? '');
  if (maxBytes <= 0) return '';
  if (Buffer.byteLength(str, 'utf8') <= maxBytes) return str;
  let out = '';
  let used = 0;
  for (const ch of str) {
    const chBytes = Buffer.byteLength(ch, 'utf8');
    if (used + chBytes > maxBytes) break;
    out += ch;
    used += chBytes;
  }
  return out;
}

/**
 * Sanitize free-form text for OSC 7501 `title` or `msg`:
 * single-line UTF-8 with all C0/DEL/C1 control characters replaced by spaces,
 * collapsed whitespace, and truncated cleanly to `maxBytes`.
 *
 * @param {unknown} value
 * @param {number} maxBytes
 * @returns {string}
 */
export function sanitizeOsc7501Text(value, maxBytes) {
  if (value === null || value === undefined) return '';
  const cleaned = String(value).replace(CONTROL_CHARS_RE, ' ').replace(/\s+/g, ' ').trim();
  return truncateUtf8Bytes(cleaned, maxBytes);
}

/**
 * Normalize an arbitrary identifier (UUID, loop ID, approval ID, domain name)
 * into a valid OSC 7501 path segment (`[A-Za-z0-9_.+-]{1,32}`).
 *
 * @param {unknown} raw
 * @param {string} [fallback='item']
 * @returns {string}
 */
export function sanitizeOsc7501Segment(raw, fallback = 'item') {
  const cleaned = String(raw ?? '')
    .trim()
    .replace(/[^A-Za-z0-9_.+-]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 32);
  if (cleaned && SEGMENT_RE.test(cleaned)) {
    return cleaned;
  }
  return SEGMENT_RE.test(fallback) ? fallback : 'item';
}

/**
 * Validate an OSC 7501 hierarchical record `id`.
 *
 * @param {string} id
 * @returns {boolean}
 */
export function isValidOsc7501Id(id) {
  if (typeof id !== 'string' || id.length === 0) return false;
  if (Buffer.byteLength(id, 'utf8') > OSC_7501_MAX_ID_BYTES) return false;
  const segments = id.split('/');
  if (segments.length > OSC_7501_MAX_ID_DEPTH) return false;
  return segments.every((seg) => SEGMENT_RE.test(seg));
}

/**
 * Build a valid hierarchical OSC 7501 record `id` from path segments.
 *
 * @param {...string} segments
 * @returns {string}
 */
export function buildOsc7501Id(...segments) {
  const parts = segments
    .flatMap((s) => String(s ?? '').split('/'))
    .map((s) => s.trim())
    .filter(Boolean)
    .slice(0, OSC_7501_MAX_ID_DEPTH)
    .map((s) => sanitizeOsc7501Segment(s));
  if (parts.length === 0) return 'item';
  let candidate = parts.join('/');
  while (Buffer.byteLength(candidate, 'utf8') > OSC_7501_MAX_ID_BYTES && parts.length > 1) {
    parts.pop();
    candidate = parts.join('/');
  }
  return candidate.slice(0, OSC_7501_MAX_ID_BYTES);
}

/**
 * Format an OSC 7501 Program Status Protocol v0.4 sequence.
 *
 * @param {{
 *   state: 'idle' | 'working' | 'done' | 'blocked' | 'error' | 'clear',
 *   id?: string | null,
 *   kind?: 'permission' | 'question' | 'auth' | null,
 *   progress?: number | null,
 *   app?: string | null,
 *   title?: string | null,
 *   msg?: string | null,
 * }} record
 * @returns {string}
 */
export function formatOsc7501(record) {
  if (!record || typeof record !== 'object') {
    throw new Error('OSC 7501 record must be an object');
  }
  const {
    state,
    id = null,
    kind = null,
    progress = null,
    app = null,
    title = null,
    msg = null,
  } = record;

  if (!OSC_7501_STATES.includes(state)) {
    throw new Error(
      `Invalid OSC 7501 state "${state}". Expected one of: ${OSC_7501_STATES.join(', ')}`,
    );
  }

  if (id !== null && id !== undefined && id !== '') {
    if (!isValidOsc7501Id(id)) {
      throw new Error(`Invalid OSC 7501 id "${id}"`);
    }
  }

  if (state === 'clear') {
    const clearPairs = [];
    if (id) clearPairs.push(`id=${id}`);
    clearPairs.push('state=clear');
    return `${ESC}]7501;${clearPairs.join(':')}${ST}`;
  }

  if (kind !== null && kind !== undefined) {
    if (state !== 'blocked') {
      throw new Error(`OSC 7501 kind="${kind}" is only valid when state="blocked"`);
    }
    if (!OSC_7501_BLOCKED_KINDS.includes(kind)) {
      throw new Error(
        `Invalid OSC 7501 blocked kind "${kind}". Expected one of: ${OSC_7501_BLOCKED_KINDS.join(', ')}`,
      );
    }
  }

  let normalizedProgress = null;
  if (progress !== null && progress !== undefined) {
    if (state !== 'working' && state !== 'blocked') {
      throw new Error(`OSC 7501 progress is only valid when state is "working" or "blocked"`);
    }
    const n = Math.round(Number(progress));
    if (!Number.isFinite(n) || n < 0 || n > 100) {
      throw new Error(`Invalid OSC 7501 progress "${progress}". Expected integer 0..=100`);
    }
    normalizedProgress = n;
  }

  let normalizedApp = null;
  if (app !== null && app !== undefined && app !== '') {
    const candidate = sanitizeOsc7501Segment(app, 'stateset');
    if (!APP_RE.test(candidate)) {
      throw new Error(`Invalid OSC 7501 app "${app}"`);
    }
    normalizedApp = candidate;
  }

  const basePairs = [];
  if (id) basePairs.push(`id=${id}`);
  basePairs.push(`state=${state}`);
  if (kind) basePairs.push(`kind=${kind}`);
  if (normalizedProgress !== null) basePairs.push(`progress=${normalizedProgress}`);
  if (normalizedApp) basePairs.push(`app=${normalizedApp}`);

  let cleanTitle = sanitizeOsc7501Text(title, OSC_7501_MAX_TITLE_BYTES);
  let cleanMsg = sanitizeOsc7501Text(msg, OSC_7501_MAX_MSG_BYTES);

  const buildSeq = (t, m) => {
    const pairs = [...basePairs];
    if (t) pairs.push(`title=${Buffer.from(t, 'utf8').toString('base64')}`);
    if (m) pairs.push(`msg=${Buffer.from(m, 'utf8').toString('base64')}`);
    return `${ESC}]7501;${pairs.join(':')}${ST}`;
  };

  let seq = buildSeq(cleanTitle, cleanMsg);
  if (Buffer.byteLength(seq, 'utf8') > OSC_7501_MAX_BYTES) {
    // Shrink msg first, then title, keeping sequence strictly <= 4096 bytes.
    let msgBudget = Buffer.byteLength(cleanMsg, 'utf8');
    while (Buffer.byteLength(seq, 'utf8') > OSC_7501_MAX_BYTES && msgBudget > 0) {
      msgBudget = Math.max(0, msgBudget - 64);
      cleanMsg = truncateUtf8Bytes(cleanMsg, msgBudget);
      seq = buildSeq(cleanTitle, cleanMsg);
    }
    let titleBudget = Buffer.byteLength(cleanTitle, 'utf8');
    while (Buffer.byteLength(seq, 'utf8') > OSC_7501_MAX_BYTES && titleBudget > 0) {
      titleBudget = Math.max(0, titleBudget - 32);
      cleanTitle = truncateUtf8Bytes(cleanTitle, titleBudget);
      seq = buildSeq(cleanTitle, cleanMsg);
    }
  }

  return seq;
}

/**
 * Stateful OSC 7501 Program Status Reporter for StateSet CLI & server blocks.
 *
 * Writes only when enabled (default: TTY stream and not in `--json` mode) so
 * piped machine-readable output is never corrupted by terminal escape sequences.
 */
export class ProgramStatusReporter {
  /**
   * @param {{
   *   app?: string,
   *   stream?: { write: (data: string) => unknown, isTTY?: boolean } | null,
   *   enabled?: boolean | null,
   * }} [options]
   */
  constructor({ app = 'stateset', stream = null, enabled = null } = {}) {
    this.app = sanitizeOsc7501Segment(app, 'stateset');
    this.stream = stream ?? (process.stderr?.isTTY ? process.stderr : process.stdout);
    this.enabled = enabled !== null ? Boolean(enabled) : Boolean(this.stream?.isTTY);
    /** @type {Set<string>} */
    this._activeChildIds = new Set();
    /** @type {string | null} */
    this._lastSequence = null;
  }

  /**
   * Emit a status report. Returns the formatted sequence when emitted, or null when disabled.
   *
   * @param {{
   *   state: 'idle' | 'working' | 'done' | 'blocked' | 'error' | 'clear',
   *   id?: string | null,
   *   kind?: 'permission' | 'question' | 'auth' | null,
   *   progress?: number | null,
   *   title?: string | null,
   *   msg?: string | null,
   * }} record
   * @returns {string | null}
   */
  report(record) {
    const withApp =
      record.state === 'clear'
        ? record
        : {
            ...record,
            app: record.app ?? this.app,
          };
    const seq = formatOsc7501(withApp);
    if (record.id) {
      if (record.state === 'clear') {
        this._activeChildIds.delete(record.id);
      } else {
        this._activeChildIds.add(record.id);
      }
    }
    if (!this.enabled || !this.stream || typeof this.stream.write !== 'function') {
      return null;
    }
    this._lastSequence = seq;
    try {
      this.stream.write(seq);
    } catch {
      // Best-effort terminal emission; never crash commerce operations on broken pty.
    }
    return seq;
  }

  idle(title = null, msg = null, id = null) {
    return this.report({ state: 'idle', id, title, msg });
  }

  working(title = null, msg = null, { progress = null, id = null } = {}) {
    return this.report({ state: 'working', id, title, msg, progress });
  }

  blocked(kind = 'permission', title = null, msg = null, { progress = null, id = null } = {}) {
    return this.report({ state: 'blocked', kind, id, title, msg, progress });
  }

  done(title = null, msg = null, id = null) {
    return this.report({ state: 'done', id, title, msg });
  }

  error(title = null, msg = null, id = null) {
    return this.report({ state: 'error', id, title, msg });
  }

  clear(id = null) {
    return this.report({ state: 'clear', id });
  }

  clearAll() {
    for (const childId of [...this._activeChildIds]) {
      this.clear(childId);
    }
    return this.clear(null);
  }

  getActiveChildIds() {
    return [...this._activeChildIds];
  }
}

// ---------------------------------------------------------------------------
// OSC 7577 — Program Resume Protocol (v0.6)
// ---------------------------------------------------------------------------

export const OSC_7577_TOKEN_ENV = 'OSC7577_TOKEN';
export const OSC_7577_MAX_BYTES = 2048;
export const OSC_7577_MAX_ARGV = 64;

const OSC_7577_TOKEN_RE = /^[A-Za-z0-9_-]{22,64}$/;

// CLI flags whose values hold sensitive credentials and MUST NEVER appear in
// OSC 7577 saved resume records.
const SECRET_FLAGS_WITH_VALUE = new Set([
  '--token',
  '--api-key',
  '--jwt-secret',
  '--password',
  '--secret',
  '--signing-key',
  '--webhook-secret',
  '--stripe-secret-key',
  '--sync-hub-token',
  '--operator-key',
]);

/**
 * Validate an `OSC7577_TOKEN` value per OSC 7577 §Token environment variable.
 *
 * @param {unknown} token
 * @returns {boolean}
 */
export function isValidOsc7577Token(token) {
  return typeof token === 'string' && OSC_7577_TOKEN_RE.test(token);
}

/**
 * Return a copy of `env` with `OSC7577_TOKEN` removed so child processes
 * spawned by StateSet cannot overwrite or spoof the parent's resume record.
 *
 * @param {NodeJS.ProcessEnv} [env]
 * @returns {Record<string, string | undefined>}
 */
export function stripOsc7577FromEnv(env = process.env) {
  const copy = { ...env };
  delete copy[OSC_7577_TOKEN_ENV];
  return copy;
}

/**
 * Remove secret-bearing CLI flags (and their values) before reporting `argv`
 * over OSC 7577.
 *
 * @param {string[]} argv
 * @returns {string[]}
 */
export function sanitizeResumeArgv(argv) {
  if (!Array.isArray(argv)) return [];
  const cleaned = [];
  for (let i = 0; i < argv.length; i += 1) {
    const arg = String(argv[i]);
    const eqIndex = arg.indexOf('=');
    const flagName = eqIndex > 0 ? arg.slice(0, eqIndex) : arg;
    if (SECRET_FLAGS_WITH_VALUE.has(flagName)) {
      if (eqIndex === -1 && i + 1 < argv.length) {
        i += 1; // skip secret value
      }
      continue;
    }
    cleaned.push(arg);
  }
  return cleaned;
}

/**
 * Check whether an `argv[0]` command is valid per OSC 7577:
 * either an absolute path OR a bare command name (no slashes, not starting with `-`).
 *
 * @param {string} cmd
 * @returns {boolean}
 */
export function isValidResumeCommand(cmd) {
  if (typeof cmd !== 'string' || cmd.length === 0) return false;
  if (cmd.includes('\0')) return false;
  if (path.isAbsolute(cmd)) return true;
  if (cmd.startsWith('-')) return false;
  if (cmd.includes('/') || cmd.includes('\\')) return false;
  return true;
}

/**
 * Compute the OSC 7577 MAC: lowercase 64-char hex SHA-256 of `<body_before_mac>:<token>`.
 *
 * @param {string} bodyBeforeMac
 * @param {string} token
 * @returns {string}
 */
export function computeOsc7577Mac(bodyBeforeMac, token) {
  return crypto.createHash('sha256').update(`${bodyBeforeMac}:${token}`, 'utf8').digest('hex');
}

/**
 * Format an OSC 7577 Program Resume Protocol v0.6 sequence.
 *
 * @param {{
 *   pid?: number,
 *   time?: number,
 *   argv?: string[] | null,
 *   cwd?: string | null,
 *   clear?: boolean,
 *   token: string,
 * }} options
 * @returns {string}
 */
export function formatOsc7577({
  pid = process.pid,
  time = Math.floor(Date.now() / 1000),
  argv = null,
  cwd = null,
  clear = false,
  token,
}) {
  if (!isValidOsc7577Token(token)) {
    throw new Error('OSC 7577 requires a valid 22-64 character [A-Za-z0-9_-] token');
  }
  if (!Number.isInteger(pid) || pid <= 0) {
    throw new Error(`Invalid OSC 7577 pid "${pid}"`);
  }
  if (!Number.isInteger(time) || time <= 0) {
    throw new Error(`Invalid OSC 7577 time "${time}"`);
  }

  const hasArgv = Array.isArray(argv) && argv.length > 0;
  if (Boolean(clear) === hasArgv) {
    throw new Error('OSC 7577 report must specify exactly one of argv or clear=true');
  }

  const pairs = [`pid=${pid}`, `time=${time}`];

  if (clear) {
    pairs.push('clear=1');
  } else {
    if (argv.length > OSC_7577_MAX_ARGV) {
      throw new Error(`OSC 7577 argv exceeds maximum of ${OSC_7577_MAX_ARGV} elements`);
    }
    if (!isValidResumeCommand(argv[0])) {
      throw new Error(
        `Invalid OSC 7577 argv[0] "${argv[0]}": must be an absolute path or bare command name`,
      );
    }
    for (const elem of argv) {
      if (typeof elem !== 'string' || elem.includes('\0')) {
        throw new Error('OSC 7577 argv elements must be strings without NUL bytes');
      }
    }
    const encodedArgv = argv.map((a) => Buffer.from(a, 'utf8').toString('base64')).join(',');
    pairs.push(`argv=${encodedArgv}`);

    if (cwd !== null && cwd !== undefined && cwd !== '') {
      if (!path.isAbsolute(cwd) || cwd.includes('\0')) {
        throw new Error(`Invalid OSC 7577 cwd "${cwd}": must be an absolute path`);
      }
      pairs.push(`cwd=${Buffer.from(cwd, 'utf8').toString('base64')}`);
    }
  }

  const body = pairs.join(':');
  const mac = computeOsc7577Mac(body, token);
  const seq = `${ESC}]7577;${body}:mac=${mac}${ST}`;

  if (Buffer.byteLength(seq, 'utf8') > OSC_7577_MAX_BYTES) {
    throw new Error(
      `OSC 7577 sequence exceeds ${OSC_7577_MAX_BYTES}-byte minimum terminal limit (${Buffer.byteLength(seq, 'utf8')} bytes)`,
    );
  }

  return seq;
}

/**
 * Stateful OSC 7577 Program Resume Reporter.
 *
 * Automatically checks `OSC7577_TOKEN` and never leaks the token.
 * Per OSC 7577 §Guidance for programs:
 *   - Call `clear()` ONLY on explicit user exit (e.g. `SIGINT`, `/exit`, normal exit).
 *   - Do NOT call `clear()` on `SIGTERM` or `SIGHUP` (terminal shutdown), so Rex
 *     preserves the resume record across restarts.
 */
export class ProgramResumeReporter {
  /**
   * @param {{
   *   token?: string | null,
   *   stream?: { write: (data: string) => unknown, isTTY?: boolean } | null,
   *   enabled?: boolean | null,
   *   pid?: number,
   * }} [options]
   */
  constructor({ token = undefined, stream = null, enabled = null, pid = process.pid } = {}) {
    const resolvedToken = token !== undefined ? token : process.env[OSC_7577_TOKEN_ENV] || null;
    this._token = isValidOsc7577Token(resolvedToken) ? resolvedToken : null;
    this.pid = pid;
    this.stream = stream ?? (process.stderr?.isTTY ? process.stderr : process.stdout);
    this.enabled =
      enabled !== null
        ? Boolean(enabled && this._token)
        : Boolean(this._token && this.stream?.isTTY);
    this._reported = false;
  }

  /** @returns {boolean} */
  isSupported() {
    return Boolean(this._token);
  }

  /**
   * Report the command Rex should use to resume this block.
   *
   * @param {{ argv: string[], cwd?: string | null, time?: number }} options
   * @returns {string | null}
   */
  report({ argv, cwd = null, time = Math.floor(Date.now() / 1000) }) {
    if (!this.enabled || !this._token || !this.stream || typeof this.stream.write !== 'function') {
      return null;
    }
    const sanitized = sanitizeResumeArgv(argv);
    if (sanitized.length === 0) return null;
    try {
      const seq = formatOsc7577({
        pid: this.pid,
        time,
        argv: sanitized,
        cwd: cwd ? path.resolve(cwd) : null,
        token: this._token,
      });
      this.stream.write(seq);
      this._reported = true;
      return seq;
    } catch {
      // If command exceeds 2048 bytes after a prior report, clear per OSC 7577 §Limits.
      if (this._reported) {
        this.clear({ time });
      }
      return null;
    }
  }

  /**
   * Clear the resume record on explicit user exit (NOT on SIGTERM/SIGHUP).
   *
   * @param {{ time?: number }} [options]
   * @returns {string | null}
   */
  clear({ time = Math.floor(Date.now() / 1000) } = {}) {
    if (!this.enabled || !this._token || !this.stream || typeof this.stream.write !== 'function') {
      return null;
    }
    try {
      const seq = formatOsc7577({
        pid: this.pid,
        time,
        clear: true,
        token: this._token,
      });
      this.stream.write(seq);
      this._reported = false;
      return seq;
    } catch {
      return null;
    }
  }

  /**
   * Signal-aware shutdown helper: clears ONLY on explicit user exit (`SIGINT` or
   * normal exit) and preserves the resume record on `SIGTERM`/`SIGHUP`.
   *
   * @param {string | null} [signal]
   * @returns {boolean} true if cleared, false if preserved for resume
   */
  handleShutdownSignal(signal = null) {
    if (signal === 'SIGTERM' || signal === 'SIGHUP') {
      return false;
    }
    return this.clear() !== null;
  }
}

// ---------------------------------------------------------------------------
// Rex Environment & CLI Discovery
// ---------------------------------------------------------------------------

/**
 * Resolve Rex's configuration directory (`REX_CONFIG` parent, `$XDG_CONFIG_HOME/rex`,
 * or `~/.config/rex` on POSIX / `%AppData%\rex` on Windows).
 *
 * @param {NodeJS.ProcessEnv} [env]
 * @returns {{ configDir: string, initLuaPath: string }}
 */
export function resolveRexConfigPaths(env = process.env) {
  if (env.REX_CONFIG && env.REX_CONFIG.trim()) {
    const initLuaPath = path.resolve(env.REX_CONFIG.trim());
    return {
      configDir: path.dirname(initLuaPath),
      initLuaPath,
    };
  }
  if (process.platform === 'win32' && env.APPDATA) {
    const configDir = path.join(env.APPDATA, 'rex');
    return { configDir, initLuaPath: path.join(configDir, 'init.lua') };
  }
  const base =
    env.XDG_CONFIG_HOME && env.XDG_CONFIG_HOME.trim()
      ? path.resolve(env.XDG_CONFIG_HOME.trim())
      : path.join(os.homedir(), '.config');
  const configDir = path.join(base, 'rex');
  return { configDir, initLuaPath: path.join(configDir, 'init.lua') };
}

/**
 * Detect whether the current process is executing inside a Superlogical Rex block.
 * Never returns the value of `OSC7577_TOKEN` — only a boolean indicator.
 *
 * @param {NodeJS.ProcessEnv} [env]
 */
export function detectRexEnvironment(env = process.env) {
  const blockId = env.REX_BLOCK || null;
  const clientId = env.REX_CLIENT || null;
  const serverAddress = env.REX_SERVER || null;
  const hasResumeToken = isValidOsc7577Token(env[OSC_7577_TOKEN_ENV]);
  const inRex = Boolean(blockId || clientId || serverAddress || env.TERM === 'xterm-rex');
  const { configDir, initLuaPath } = resolveRexConfigPaths(env);

  return {
    inRex,
    blockId,
    clientId,
    serverAddress,
    hasResumeToken,
    osc7501Ready: Boolean(process.stderr?.isTTY || process.stdout?.isTTY),
    osc7577Ready: Boolean(hasResumeToken && (process.stderr?.isTTY || process.stdout?.isTTY)),
    configDir,
    initLuaPath,
  };
}

/**
 * Inspect whether the `rex` binary is installed and return its parsed version metadata.
 *
 * @param {{ bin?: string, timeoutMs?: number }} [options]
 */
export function checkRexCli({ bin = 'rex', timeoutMs = 4000 } = {}) {
  try {
    const stdout = execFileSync(bin, ['version'], {
      encoding: 'utf8',
      timeout: timeoutMs,
      env: stripOsc7577FromEnv(),
      stdio: ['ignore', 'pipe', 'pipe'],
    }).trim();
    const versionMatch = /rex\s+([0-9]+\.[0-9]+\.[0-9]+[^\s]*)/i.exec(stdout);
    const apiMatch = /api revision:\s*(\d+)/i.exec(stdout);
    return {
      installed: true,
      bin,
      raw: stdout,
      version: versionMatch ? versionMatch[1] : null,
      apiRevision: apiMatch ? Number.parseInt(apiMatch[1], 10) : null,
    };
  } catch (err) {
    return {
      installed: false,
      bin,
      raw: null,
      version: null,
      apiRevision: null,
      error: err instanceof Error ? err.message : String(err),
    };
  }
}

/**
 * Execute a `rex` subcommand safely via `execFile` (no shell interpolation,
 * `OSC7577_TOKEN` stripped from child env).
 *
 * @param {string[]} args
 * @param {{ bin?: string, timeoutMs?: number, input?: string | null, env?: NodeJS.ProcessEnv }} [options]
 */
export async function runRexCommand(
  args,
  { bin = 'rex', timeoutMs = 15_000, input = null, env = process.env } = {},
) {
  if (!Array.isArray(args) || args.length === 0) {
    throw new Error('runRexCommand requires a non-empty args array');
  }
  const childEnv = stripOsc7577FromEnv(env);
  if (input !== null && input !== undefined) {
    return new Promise((resolve) => {
      const child = execFile(
        bin,
        args,
        { encoding: 'utf8', timeout: timeoutMs, env: childEnv, maxBuffer: 4 * 1024 * 1024 },
        (error, stdout, stderr) => {
          resolve({
            ok: !error,
            code: error && typeof error.code === 'number' ? error.code : error ? 1 : 0,
            stdout: stdout || '',
            stderr: stderr || '',
            error: error ? error.message : null,
          });
        },
      );
      child.stdin?.end(String(input), 'utf8');
    });
  }
  try {
    const { stdout, stderr } = await execFileAsync(bin, args, {
      encoding: 'utf8',
      timeout: timeoutMs,
      env: childEnv,
      maxBuffer: 4 * 1024 * 1024,
    });
    return { ok: true, code: 0, stdout: stdout || '', stderr: stderr || '', error: null };
  } catch (err) {
    return {
      ok: false,
      code: typeof err?.code === 'number' ? err.code : 1,
      stdout: err?.stdout || '',
      stderr: err?.stderr || '',
      error: err instanceof Error ? err.message : String(err),
    };
  }
}
