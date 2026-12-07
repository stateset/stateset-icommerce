/**
 * Tailscale Serve integration for StateSet iCommerce Server (Rex `--tailscale` model).
 *
 * Uses the host machine's `tailscale` CLI to expose the loopback iCommerce
 * server over private tailnet HTTPS (`https://<machine>.<tailnet>.ts.net`),
 * providing real Let's Encrypt TLS trusted by iOS without opening firewall ports.
 */

import { execFileSync } from 'node:child_process';

function execTailscale(args, { timeoutMs = 10_000 } = {}) {
  return execFileSync('tailscale', args, {
    encoding: 'utf8',
    timeout: timeoutMs,
    stdio: ['ignore', 'pipe', 'pipe'],
  }).trim();
}

/**
 * Inspect local Tailscale daemon status and MagicDNS hostname.
 */
export function getTailscaleStatus() {
  try {
    const raw = execTailscale(['status', '--json']);
    const data = JSON.parse(raw);
    const self = data?.Self || {};
    const dnsName = typeof self.DNSName === 'string' ? self.DNSName.replace(/\.$/, '') : null;
    const ips = Array.isArray(self.TailscaleIPs) ? self.TailscaleIPs : [];
    const backendState = String(data?.BackendState || 'Unknown');
    const running = backendState === 'Running';
    return {
      installed: true,
      running,
      backendState,
      hostname: self.HostName || null,
      dnsName,
      httpsUrl: dnsName ? `https://${dnsName}` : null,
      ipv4: ips.find((ip) => !ip.includes(':')) || null,
      tailnet: data?.CurrentTailnet?.Name || null,
    };
  } catch (err) {
    const notFound = err?.code === 'ENOENT';
    return {
      installed: !notFound,
      running: false,
      backendState: notFound ? 'NotInstalled' : 'Unavailable',
      hostname: null,
      dnsName: null,
      httpsUrl: null,
      ipv4: null,
      tailnet: null,
      error: err instanceof Error ? err.message : String(err),
    };
  }
}

/**
 * Enable `tailscale serve` HTTPS reverse proxy targeting the local iCommerce server port.
 */
export function enableTailscaleServe(port, { httpsPort = 443 } = {}) {
  const status = getTailscaleStatus();
  if (!status.installed) {
    throw new Error(
      'Tailscale CLI not found. Install Tailscale from https://tailscale.com/download',
    );
  }
  if (!status.running) {
    throw new Error(
      `Tailscale is not connected (state: ${status.backendState}). Run \`tailscale up\` first.`,
    );
  }

  const target = `http://127.0.0.1:${port}`;
  const args =
    httpsPort === 443
      ? ['serve', '--bg', target]
      : ['serve', '--bg', `--https=${httpsPort}`, target];

  execTailscale(args, { timeoutMs: 15_000 });

  const url = status.dnsName
    ? httpsPort === 443
      ? `https://${status.dnsName}`
      : `https://${status.dnsName}:${httpsPort}`
    : null;

  return {
    enabled: true,
    target,
    httpsPort,
    dnsName: status.dnsName,
    httpsUrl: url,
  };
}

/**
 * Disable `tailscale serve` configuration on this node.
 */
export function disableTailscaleServe() {
  execTailscale(['serve', 'reset'], { timeoutMs: 10_000 });
  return { enabled: false };
}
