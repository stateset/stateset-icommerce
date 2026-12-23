/**
 * Unit tests for Superlogical Rex Blocks protocol primitives (OSC 7501 v0.4,
 * OSC 7577 v0.6) and Lua 5.1 plugin/workspace script generation.
 */

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import {
  OSC_7501_MAX_BYTES,
  OSC_7577_MAX_BYTES,
  OSC_7577_TOKEN_ENV,
  ProgramResumeReporter,
  ProgramStatusReporter,
  WORKSPACE_PRESETS,
  buildOsc7501Id,
  buildWorkspacePlan,
  computeOsc7577Mac,
  detectRexEnvironment,
  formatOsc7501,
  formatOsc7577,
  generateInitLuaSnippet,
  generateStatesetLuaModule,
  generateWatchCommerceLuaScript,
  generateWorkspaceLuaScript,
  isValidOsc7501Id,
  isValidOsc7577Token,
  isValidResumeCommand,
  parseX12SelectionReferences,
  sanitizeOsc7501Segment,
  sanitizeOsc7501Text,
  sanitizeResumeArgv,
  stripOsc7577FromEnv,
  sumDecimalStrings,
} from '../../src/rex/index.js';

function createMemoryStream(isTTY = true) {
  const chunks = [];
  return {
    isTTY,
    chunks,
    write(data) {
      chunks.push(String(data));
      return true;
    },
  };
}

describe('OSC 7501 Program Status Protocol (v0.4)', () => {
  it('formats root and hierarchical child records with base64 UTF-8 title/msg', () => {
    const seq = formatOsc7501({
      id: 'approvals/req-1234',
      state: 'blocked',
      kind: 'permission',
      progress: 40,
      app: 'stateset-server',
      title: 'Approve refund (49.99 USD)',
      msg: 'Requested by agent:support',
    });

    assert.ok(seq.startsWith('\x1b]7501;'));
    assert.ok(seq.endsWith('\x1b\\'));
    assert.ok(seq.includes('id=approvals/req-1234'));
    assert.ok(seq.includes('state=blocked'));
    assert.ok(seq.includes('kind=permission'));
    assert.ok(seq.includes('progress=40'));
    assert.ok(seq.includes('app=stateset-server'));

    const titleMatch = /title=([A-Za-z0-9+/=]+)/.exec(seq);
    const msgMatch = /msg=([A-Za-z0-9+/=]+)/.exec(seq);
    assert.equal(
      Buffer.from(titleMatch[1], 'base64').toString('utf8'),
      'Approve refund (49.99 USD)',
    );
    assert.equal(Buffer.from(msgMatch[1], 'base64').toString('utf8'), 'Requested by agent:support');
  });

  it('strips C0, DEL, and C1 control characters from title and msg', () => {
    const dirty = 'Line 1\nLine 2\r\t\x00\x1b[31mred\x7f\u0085end';
    const clean = sanitizeOsc7501Text(dirty, 192);
    assert.equal(/[\u0000-\u001f\u007f-\u009f]/.test(clean), false);
    assert.ok(clean.includes('Line 1 Line 2'));
    assert.ok(clean.includes('end'));
  });

  it('enforces state/kind/progress grammar and clear record format', () => {
    assert.throws(() => formatOsc7501({ state: 'bogus' }), /Invalid OSC 7501 state/);
    assert.throws(
      () => formatOsc7501({ state: 'working', kind: 'permission' }),
      /only valid when state="blocked"/,
    );
    assert.throws(
      () => formatOsc7501({ state: 'idle', progress: 50 }),
      /only valid when state is "working" or "blocked"/,
    );
    assert.throws(
      () => formatOsc7501({ state: 'working', progress: 101 }),
      /Invalid OSC 7501 progress/,
    );

    assert.equal(formatOsc7501({ state: 'clear' }), '\x1b]7501;state=clear\x1b\\');
    assert.equal(
      formatOsc7501({ state: 'clear', id: 'approvals/abc' }),
      '\x1b]7501;id=approvals/abc:state=clear\x1b\\',
    );
  });

  it('keeps oversized messages within the 4096-byte OSC 7501 cap without breaking UTF-8', () => {
    const huge = '€'.repeat(3000);
    const seq = formatOsc7501({
      state: 'working',
      app: 'stateset',
      title: '🎉'.repeat(100),
      msg: huge,
    });
    assert.ok(Buffer.byteLength(seq, 'utf8') <= OSC_7501_MAX_BYTES);
    const msgMatch = /msg=([A-Za-z0-9+/=]+)/.exec(seq);
    const decoded = Buffer.from(msgMatch[1], 'base64').toString('utf8');
    assert.equal(decoded.includes('\uFFFD'), false);
  });

  it('validates and builds hierarchical IDs safely', () => {
    assert.equal(isValidOsc7501Id('approvals/req-1'), true);
    assert.equal(isValidOsc7501Id('bad id/with space'), false);
    assert.equal(isValidOsc7501Id('a/b/c/d/e/f/g/h/i'), false); // 9 levels > 8 max
    assert.equal(sanitizeOsc7501Segment('order: 123 / foo'), 'order-123-foo');
    const built = buildOsc7501Id('kernel-approvals', '01958b3a-4432-7d00-9abc-1234567890ef');
    assert.equal(isValidOsc7501Id(built), true);
  });

  it('tracks child records and stays silent when disabled (non-TTY / JSON mode)', () => {
    const tty = createMemoryStream(true);
    const reporter = new ProgramStatusReporter({ app: 'stateset-server', stream: tty });
    reporter.blocked('permission', 'Approval', 'Refund', { id: 'approvals/a1' });
    reporter.error('DLQ', '1 dead-letter', 'outbox/dlq');
    assert.deepEqual(reporter.getActiveChildIds().sort(), ['approvals/a1', 'outbox/dlq']);
    reporter.clearAll();
    assert.deepEqual(reporter.getActiveChildIds(), []);
    assert.equal(tty.chunks.at(-1), '\x1b]7501;state=clear\x1b\\');

    const pipe = createMemoryStream(false);
    const silent = new ProgramStatusReporter({ app: 'stateset', stream: pipe });
    assert.equal(silent.idle('Ready'), null);
    assert.equal(pipe.chunks.length, 0);
  });
});

describe('OSC 7577 Program Resume Protocol (v0.6)', () => {
  const SPEC_TOKEN = 'dummy-token-replace-me';

  it('matches all official Superlogical OSC 7577 specification test vectors byte-for-byte', () => {
    // Vector 1: Neovim session restore
    const nvimSeq = formatOsc7577({
      pid: 74877,
      time: 1795543200,
      argv: ['nvim', '-S', '/home/user/.local/state/nvim/sessions/8f2c1d.vim'],
      token: SPEC_TOKEN,
    });
    assert.equal(
      nvimSeq,
      '\x1b]7577;pid=74877:time=1795543200:argv=bnZpbQ==,LVM=,L2hvbWUvdXNlci8ubG9jYWwvc3RhdGUvbnZpbS9zZXNzaW9ucy84ZjJjMWQudmlt:mac=9dbb99bfb856749a87563839d7ce9062818d78cf25909db93f309e0cd3b1909b\x1b\\',
    );

    // Vector 2: Clean exit clear=1
    const clearSeq = formatOsc7577({
      pid: 74877,
      time: 1795543200,
      clear: true,
      token: SPEC_TOKEN,
    });
    assert.equal(
      clearSeq,
      '\x1b]7577;pid=74877:time=1795543200:clear=1:mac=c30603369f98fef581a4098be889175b0c74f0641e49f8b25f4326cb38f97c93\x1b\\',
    );

    // Vector 3: lazygit with cwd
    const lazygitSeq = formatOsc7577({
      pid: 74877,
      time: 1795543200,
      argv: ['lazygit'],
      cwd: '/home/user/src/project',
      token: SPEC_TOKEN,
    });
    assert.equal(
      lazygitSeq,
      '\x1b]7577;pid=74877:time=1795543200:argv=bGF6eWdpdA==:cwd=L2hvbWUvdXNlci9zcmMvcHJvamVjdA==:mac=35cb909805c380336efd3689a125acc774a9dec8422a1d21492ebec06ca758e1\x1b\\',
    );

    assert.ok(Buffer.byteLength(nvimSeq, 'utf8') <= OSC_7577_MAX_BYTES);
    assert.equal(
      computeOsc7577Mac('pid=74877:time=1795543200:clear=1', SPEC_TOKEN),
      'c30603369f98fef581a4098be889175b0c74f0641e49f8b25f4326cb38f97c93',
    );
  });

  it('rejects relative commands, relative cwd, invalid tokens, and simultaneous argv+clear', () => {
    assert.equal(isValidOsc7577Token('short'), false);
    assert.equal(isValidOsc7577Token(SPEC_TOKEN), true);
    assert.equal(isValidResumeCommand('stateset-server'), true);
    assert.equal(isValidResumeCommand('/usr/local/bin/stateset-server'), true);
    assert.equal(isValidResumeCommand('./run.sh'), false);
    assert.equal(isValidResumeCommand('-flag'), false);

    assert.throws(
      () => formatOsc7577({ pid: 100, time: 1795543200, argv: ['./run.sh'], token: SPEC_TOKEN }),
      /absolute path or bare command/,
    );
    assert.throws(
      () =>
        formatOsc7577({
          pid: 100,
          time: 1795543200,
          argv: ['stateset-server'],
          cwd: 'relative/dir',
          token: SPEC_TOKEN,
        }),
      /must be an absolute path/,
    );
    assert.throws(
      () =>
        formatOsc7577({
          pid: 100,
          time: 1795543200,
          argv: ['stateset-server'],
          clear: true,
          token: SPEC_TOKEN,
        }),
      /exactly one of argv or clear=true/,
    );
  });

  it('strips sensitive flags from argv and strips OSC7577_TOKEN from child envs', () => {
    const sanitized = sanitizeResumeArgv([
      'stateset-mcp-http',
      '--db',
      '/tmp/store.db',
      '--api-key',
      'super-secret-api-key-12345',
      '--token=ss_srv_secret',
      '--jwt-secret',
      'hs256-secret',
      '--port',
      '8090',
    ]);
    assert.deepEqual(sanitized, ['stateset-mcp-http', '--db', '/tmp/store.db', '--port', '8090']);

    const childEnv = stripOsc7577FromEnv({
      PATH: '/usr/bin',
      [OSC_7577_TOKEN_ENV]: SPEC_TOKEN,
    });
    assert.equal(childEnv[OSC_7577_TOKEN_ENV], undefined);
    assert.equal(childEnv.PATH, '/usr/bin');
  });

  it('clears on SIGINT but preserves resume record on SIGTERM and SIGHUP', () => {
    const stream = createMemoryStream(true);
    const reporter = new ProgramResumeReporter({
      token: SPEC_TOKEN,
      stream,
      pid: 4242,
    });

    const reported = reporter.report({
      argv: ['stateset-server', 'run', '--db', '/tmp/store.db', '--token', 'secret-token'],
      cwd: '/tmp',
      time: 1795543200,
    });
    assert.ok(reported);
    assert.equal(reported.includes(SPEC_TOKEN), false);
    assert.equal(reported.includes('secret-token'), false);

    // SIGTERM & SIGHUP MUST preserve resume record per OSC 7577 spec
    assert.equal(reporter.handleShutdownSignal('SIGTERM'), false);
    assert.equal(reporter.handleShutdownSignal('SIGHUP'), false);
    assert.equal(stream.chunks.length, 1);

    // SIGINT clears the record
    assert.equal(reporter.handleShutdownSignal('SIGINT'), true);
    assert.equal(stream.chunks.length, 2);
    assert.ok(stream.chunks[1].includes('clear=1'));
  });

  it('detects Rex environment without exposing the OSC7577_TOKEN value', () => {
    const detected = detectRexEnvironment({
      REX_BLOCK: 'blk_1234',
      REX_CLIENT: 'cli_5678',
      REX_SERVER: 'unix:///tmp/rex.sock',
      [OSC_7577_TOKEN_ENV]: SPEC_TOKEN,
      XDG_CONFIG_HOME: '/tmp/xdg',
    });
    assert.equal(detected.inRex, true);
    assert.equal(detected.blockId, 'blk_1234');
    assert.equal(detected.hasResumeToken, true);
    assert.equal(detected.configDir, '/tmp/xdg/rex');
    assert.equal(JSON.stringify(detected).includes(SPEC_TOKEN), false);
  });
});

describe('Rex Lua Plugin, Workspace Generators, X12 Parser & Exact Math', () => {
  it('generates valid workspace plans and Lua scripts for all 9 presets', () => {
    assert.deepEqual([...WORKSPACE_PRESETS].sort(), [
      'compact',
      'data',
      'edi',
      'finance',
      'full',
      'mcp',
      'storefront',
      'support',
      'swarm',
    ]);
    for (const preset of WORKSPACE_PRESETS) {
      const plan = buildWorkspacePlan({
        dbPath: '/tmp/store.db',
        preset,
        serverPort: 3847,
        mcpPort: 8090,
      });
      assert.equal(plan.preset, preset);
      assert.ok(plan.blocks.length >= 2);
      const script = generateWorkspaceLuaScript({ ...plan, sessionId: 'commerce-ops' });
      assert.ok(script.includes('rex.session.new_window'));
      assert.ok(script.includes('com.superlogical.terminal.shell'));
      assert.ok(script.includes('session_id = "commerce-ops"'));
      if (plan.openNonTerminalViews) {
        assert.ok(
          script.includes('session.open_items'),
          `${preset} should open non-terminal views`,
        );
        assert.ok(script.includes('export-views'), `${preset} should export live views`);
      }
    }
    const swarmPlan = buildWorkspacePlan({ dbPath: '/tmp/store.db', preset: 'swarm' });
    assert.equal(swarmPlan.blocks.length, 4);
    assert.ok(swarmPlan.blocks.some((b) => b.command?.includes('--agent')));
  });

  it('generates stateset.lua with all 16 Rex Command Palette actions, 15 bindings, multi-store resume trust, and watch-commerce.lua', () => {
    const lua = generateStatesetLuaModule({
      dbPath: '/tmp/store.db',
      operator: 'operator:dom',
      serverUrl: 'http://127.0.0.1:3847',
    });
    for (const actionName of [
      'stateset_workspace',
      'stateset_open_data',
      'stateset_browse_store',
      'stateset_send_selection',
      'stateset_approvals',
      'stateset_outbox',
      'stateset_attention',
      'stateset_orders',
      'stateset_agent_split',
      'stateset_audit_verify',
      'stateset_open_finance',
      'stateset_explain_selected',
      'stateset_swarm',
      'stateset_switch_store',
      'stateset_toggle_apply',
      'stateset_playbooks',
    ]) {
      assert.ok(lua.includes(`name = "${actionName}"`), `missing rex.action ${actionName}`);
    }
    assert.ok(lua.includes('rex.ui.pick'));
    assert.ok(lua.includes('rex.ui.input'));
    assert.ok(lua.includes('rex.exec'));
    assert.ok(lua.includes('rex.json.decode'));
    assert.ok(lua.includes('session.open_items'));
    assert.ok(lua.includes('ctrl+g > d'));
    assert.ok(lua.includes('ctrl+g > b'));
    assert.ok(lua.includes('ctrl+g > e'));
    assert.ok(lua.includes('ctrl+g > m'));
    assert.ok(lua.includes('ctrl+g > x'));
    assert.ok(lua.includes('ctrl+g > p'));
    assert.ok(lua.includes('ctrl+g > k'));
    assert.equal(lua.includes('rex.invoke('), false);

    const watcher = generateWatchCommerceLuaScript();
    assert.ok(watcher.includes('rex.on("terminal.program_status_changed"'));
    assert.ok(watcher.includes('rex.on("block_creators_changed"'));
    assert.ok(watcher.includes('rex.session.set_block_label'));

    const snippet = generateInitLuaSnippet({ dbPath: '/tmp/store.db', operator: 'operator:dom' });
    assert.ok(snippet.includes('require("stateset").setup'));
  });

  it('parses X12 EDI segments (850/810/856) from text selections and adds exact decimals without float drift', () => {
    const tokens = new Set();
    const edi = parseX12SelectionReferences({
      rawTexts: [
        'ISA*00*          *00*          *ZZ*ACME           *ZZ*STATESET       *260401*1200*U*00401*000000101*0*P*>~ST*850*0001~BEG*00*SA*PO-88421**20260401~PO1*1*10*EA*24.50**VP*SKU-WIDGET-9~SE*4*0001~',
        'ST*810*0002~BIG*20260402*INV-99012*20260401*PO-88421~ST*856*0003~BSN*00*ASN-7710*20260402*1400~PRF*PO-88421~',
      ],
      tokens,
    });
    assert.equal(edi.detected, true);
    assert.deepEqual(edi.transactionSets.sort(), ['810', '850', '856']);
    assert.ok(edi.poNumbers.includes('PO-88421'));
    assert.ok(edi.invoiceNumbers.includes('INV-99012'));
    assert.ok(edi.shipmentIds.includes('ASN-7710'));
    assert.ok(edi.skus.includes('SKU-WIDGET-9'));
    assert.ok(tokens.has('PO-88421'));
    assert.ok(tokens.has('INV-99012'));

    assert.equal(sumDecimalStrings(['0.10', '0.20', '19.995']), '20.295');
    assert.equal(sumDecimalStrings([]), '0.00');
  });
});
