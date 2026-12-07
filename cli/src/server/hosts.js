/**
 * Rex-style Server Hosts Registry for StateSet iCommerce CLI.
 *
 * Persists named remote/local iCommerce server endpoints under
 * `~/.config/stateset/hosts.json` (mode 0600) so operators can run:
 *   stateset-server hosts add studio https://studio.tailnet.ts.net --token ...
 *   stateset-server -S studio status
 *   stateset-server -S studio pair
 *   stateset-server -S studio events
 */

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

export const DEFAULT_HOSTS_PATH = path.join(os.homedir(), '.config', 'stateset', 'hosts.json');

function normalizeUrl(raw) {
  const trimmed = String(raw || '').trim();
  const parsed = new URL(trimmed);
  if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
    throw new Error('Server URL must use http:// or https://');
  }
  return parsed.origin;
}

function normalizeLabel(raw) {
  const label = String(raw || '').trim();
  if (!label || !/^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/.test(label)) {
    throw new Error(
      'Host label must start with an alphanumeric character and contain only letters, numbers, ., _, or -.',
    );
  }
  return label;
}

export class ServerHostsRegistry {
  constructor({ filePath = DEFAULT_HOSTS_PATH } = {}) {
    this.filePath = filePath;
  }

  load() {
    if (!fs.existsSync(this.filePath)) {
      return { defaultHost: null, hosts: [] };
    }
    try {
      const parsed = JSON.parse(fs.readFileSync(this.filePath, 'utf8'));
      const hosts = Array.isArray(parsed?.hosts) ? parsed.hosts : [];
      return {
        defaultHost: typeof parsed?.defaultHost === 'string' ? parsed.defaultHost : null,
        hosts,
      };
    } catch {
      return { defaultHost: null, hosts: [] };
    }
  }

  save(state) {
    fs.mkdirSync(path.dirname(this.filePath), { recursive: true, mode: 0o700 });
    fs.writeFileSync(this.filePath, JSON.stringify(state, null, 2) + '\n', { mode: 0o600 });
    try {
      fs.chmodSync(this.filePath, 0o600);
    } catch {
      // Best effort on platforms that ignore chmod.
    }
  }

  list() {
    return this.load();
  }

  get(label) {
    const target = String(label || '')
      .trim()
      .toLowerCase();
    if (!target) return null;
    const { hosts } = this.load();
    return hosts.find((h) => h.label.toLowerCase() === target) || null;
  }

  add({ label, url, token = null, serverId = null, setDefault = false }) {
    const cleanLabel = normalizeLabel(label);
    const cleanUrl = normalizeUrl(url);
    const state = this.load();
    const now = new Date().toISOString();
    const idx = state.hosts.findIndex((h) => h.label.toLowerCase() === cleanLabel.toLowerCase());
    const entry = {
      label: cleanLabel,
      url: cleanUrl,
      token: token ? String(token).trim() : idx >= 0 ? state.hosts[idx].token : null,
      serverId: serverId || (idx >= 0 ? state.hosts[idx].serverId : null),
      addedAt: idx >= 0 ? state.hosts[idx].addedAt : now,
      updatedAt: now,
    };
    if (idx >= 0) {
      state.hosts[idx] = entry;
    } else {
      state.hosts.push(entry);
    }
    if (setDefault) {
      state.defaultHost = cleanLabel;
    }
    this.save(state);
    return entry;
  }

  remove(label) {
    const target = String(label || '')
      .trim()
      .toLowerCase();
    const state = this.load();
    const nextHosts = state.hosts.filter((h) => h.label.toLowerCase() !== target);
    if (nextHosts.length === state.hosts.length) return false;
    state.hosts = nextHosts;
    if (state.defaultHost && state.defaultHost.toLowerCase() === target) {
      state.defaultHost = null;
    }
    this.save(state);
    return true;
  }

  setDefault(label) {
    if (!label) {
      const state = this.load();
      state.defaultHost = null;
      this.save(state);
      return null;
    }
    const existing = this.get(label);
    if (!existing) {
      throw new Error(`Unknown host: ${label}`);
    }
    const state = this.load();
    state.defaultHost = existing.label;
    this.save(state);
    return existing;
  }

  /**
   * Resolve a `--server` flag (either a host label or an explicit URL).
   */
  resolveTarget(serverArg) {
    if (!serverArg) return null;
    const raw = String(serverArg).trim();
    if (/^https?:\/\//i.test(raw)) {
      return { label: raw, url: normalizeUrl(raw), token: null, isExplicitUrl: true };
    }
    const host = this.get(raw);
    if (!host) {
      throw new Error(
        `Host "${raw}" not found. Add it with: stateset-server hosts add ${raw} <url>`,
      );
    }
    return { ...host, isExplicitUrl: false };
  }
}
