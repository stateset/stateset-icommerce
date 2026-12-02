import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { buildMcpArgs, runInstallMcp, upsertCodexToml } from '../../bin/stateset-install-mcp.js';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const INSTALL_BIN = path.resolve(__dirname, '../../bin/stateset-install-mcp.js');

describe('stateset-install-mcp universal MCP auto-installer', () => {
  it('previews without writing by default, applies with backup, and cleanly uninstalls', () => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-mcp-inst-'));
    try {
      const cursorPath = path.join(tmpDir, '.cursor', 'mcp.json');
      fs.mkdirSync(path.dirname(cursorPath), { recursive: true });
      fs.writeFileSync(
        cursorPath,
        JSON.stringify({ mcpServers: { existing: { command: 'echo', args: ['hi'] } } }, null, 2),
      );

      // Preview leaves file untouched
      const preview = runInstallMcp({
        clients: ['cursor'],
        configPath: cursorPath,
        db: './demo.db',
        profile: 'checkout',
        apply: false,
      });
      assert.equal(preview.mode, 'preview');
      assert.equal(preview.results[0].written, false);
      assert.equal(preview.results[0].changed, true);
      assert.equal(
        JSON.parse(fs.readFileSync(cursorPath, 'utf8')).mcpServers['stateset-commerce'],
        undefined,
      );

      // Apply preserves existing server, creates .bak, and writes stateset-commerce
      const applied = runInstallMcp({
        clients: ['cursor'],
        configPath: cursorPath,
        db: './demo.db',
        profile: 'checkout',
        apply: true,
      });
      assert.equal(applied.results[0].written, true);
      assert.ok(fs.existsSync(applied.results[0].backupPath));

      const afterApply = JSON.parse(fs.readFileSync(cursorPath, 'utf8'));
      assert.deepEqual(afterApply.mcpServers.existing, { command: 'echo', args: ['hi'] });
      assert.deepEqual(afterApply.mcpServers['stateset-commerce'], {
        command: 'npx',
        args: [
          '-y',
          '-p',
          '@stateset/cli',
          'stateset-mcp',
          '--db',
          './demo.db',
          '--profile',
          'checkout',
        ],
      });

      // Uninstall removes only stateset-commerce
      const removed = runInstallMcp({
        clients: ['cursor'],
        configPath: cursorPath,
        uninstall: true,
        apply: true,
      });
      assert.equal(removed.results[0].written, true);
      const afterRemove = JSON.parse(fs.readFileSync(cursorPath, 'utf8'));
      assert.deepEqual(afterRemove.mcpServers.existing, { command: 'echo', args: ['hi'] });
      assert.equal(afterRemove.mcpServers['stateset-commerce'], undefined);
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  it('supports VS Code servers format and OpenAI Codex TOML upsert/removal', () => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-mcp-toml-'));
    try {
      const vscodePath = path.join(tmpDir, 'mcp.json');
      const res = runInstallMcp({
        clients: ['vscode'],
        configPath: vscodePath,
        strict: true,
        apply: true,
      });
      assert.equal(res.results[0].written, true);
      const parsed = JSON.parse(fs.readFileSync(vscodePath, 'utf8'));
      assert.equal(parsed.servers['stateset-commerce'].type, 'stdio');
      assert.ok(parsed.servers['stateset-commerce'].args.includes('--kernel-policy'));

      const existingToml = `model = "gpt-5"\n\n[mcp_servers.other]\ncommand = "echo"\nargs = ["ok"]\n`;
      const args = buildMcpArgs({ db: './store.db', profile: 'core' });
      const updated = upsertCodexToml(existingToml, args);
      assert.match(updated, /\[mcp_servers\.other\]/);
      assert.match(updated, /\[mcp_servers\.stateset-commerce\]/);
      const removed = upsertCodexToml(updated, args, { uninstall: true });
      assert.match(removed, /\[mcp_servers\.other\]/);
      assert.doesNotMatch(removed, /stateset-commerce/);
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  it('generates remote Streamable HTTP MCP & Poppy v1.0 guides for Instinct and Meta Muse', () => {
    const res = runInstallMcp({
      clients: ['instinct', 'muse'],
      publicUrl: 'https://shop.example.com',
      profile: 'checkout',
      strict: true,
    });
    assert.equal(res.results.length, 2);
    assert.equal(res.results[0].remoteGuide.endpointUrl, 'https://shop.example.com/mcp');
    assert.equal(
      res.results[0].remoteGuide.poppyUrl,
      'https://shop.example.com/.well-known/poppy.json',
    );
    assert.match(res.results[0].remoteGuide.startCommand, /stateset-mcp-http/);
    assert.match(res.results[0].remoteGuide.startCommand, /--kernel-policy/);

    assert.equal(res.results[1].remoteGuide.endpointUrl, 'https://shop.example.com/openapi.json');
    assert.equal(res.results[1].remoteGuide.portalUrl, 'https://muse.ai/platform');
    assert.match(res.results[1].remoteGuide.startCommand, /stateset-muse/);
  });

  it('supports CLI --help and --json preview execution', () => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-mcp-cli-'));
    try {
      const help = execFileSync(process.execPath, [INSTALL_BIN, '--help'], { encoding: 'utf8' });
      assert.match(help, /stateset-install-mcp/);

      const out = execFileSync(
        process.execPath,
        [
          INSTALL_BIN,
          '--client',
          'cursor',
          '--config-path',
          path.join(tmpDir, 'mcp.json'),
          '--json',
        ],
        { encoding: 'utf8' },
      );
      const parsed = JSON.parse(out);
      assert.equal(parsed.ok, true);
      assert.equal(parsed.mode, 'preview');
      assert.equal(parsed.results[0].written, false);
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });
});
