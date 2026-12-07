/**
 * Principal authentication, pairing codes, role hierarchy, and Tailscale
 * identity extraction for StateSet iCommerce Server.
 */

import crypto from 'node:crypto';

export const ROLES = Object.freeze({
  viewer: 1,
  agent: 2,
  operator: 3,
  admin: 4,
});

export const VALID_ROLES = new Set(Object.keys(ROLES));

export const SESSION_COOKIE_NAME = 'stateset_session';
export const API_KEY_COOKIE_NAME = 'stateset_console_api_key';

const TOKEN_PREFIX = 'ss_srv_';
const PAIRING_ALPHABET = 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789';

/**
 * Generate a high-entropy bearer/API token for a paired client or service.
 */
export function generatePrincipalToken() {
  return `${TOKEN_PREFIX}${crypto.randomBytes(24).toString('base64url')}`;
}

/**
 * Generate a human-typeable, high-entropy one-time pairing code (e.g. ABCD-EFGH-JKLM).
 * 12 chars from a 32-char unambiguous alphabet = 60 bits of entropy, short TTL (10 min).
 */
export function generatePairingCode() {
  const bytes = crypto.randomBytes(12);
  let chars = '';
  for (let i = 0; i < 12; i += 1) {
    chars += PAIRING_ALPHABET[bytes[i] % PAIRING_ALPHABET.length];
  }
  return `${chars.slice(0, 4)}-${chars.slice(4, 8)}-${chars.slice(8, 12)}`;
}

/**
 * Normalize a user-entered pairing code (case-insensitive, strip whitespace/hyphens).
 */
export function normalizePairingCode(raw) {
  if (typeof raw !== 'string') return '';
  return raw.toUpperCase().replace(/[^A-Z0-9]/g, '');
}

/**
 * Compute SHA-256 hex digest of a secret (token or normalized pairing code).
 */
export function hashSecret(secret) {
  return crypto.createHash('sha256').update(String(secret), 'utf8').digest('hex');
}

/**
 * Constant-time comparison of two hex digests or strings.
 */
export function constantTimeEquals(a, b) {
  if (typeof a !== 'string' || typeof b !== 'string') return false;
  const bufA = Buffer.from(a, 'utf8');
  const bufB = Buffer.from(b, 'utf8');
  if (bufA.length !== bufB.length) return false;
  return crypto.timingSafeEqual(bufA, bufB);
}

/**
 * Safely summarize a token for logs/UI without leaking secret material.
 */
export function tokenPrefix(token) {
  if (typeof token !== 'string' || token.length < 10) return '***';
  return `${token.slice(0, 11)}...`;
}

/**
 * Parse HTTP Cookie header into key-value map.
 */
export function parseCookieHeader(cookieHeader) {
  const cookies = Object.create(null);
  if (typeof cookieHeader !== 'string' || !cookieHeader.trim()) return cookies;
  for (const part of cookieHeader.split(';')) {
    const idx = part.indexOf('=');
    if (idx === -1) continue;
    const key = part.slice(0, idx).trim();
    const value = part.slice(idx + 1).trim();
    if (key) {
      try {
        cookies[key] = decodeURIComponent(value);
      } catch {
        cookies[key] = value;
      }
    }
  }
  return cookies;
}

/**
 * Extract bearer/API token from Authorization, X-API-Key, or session cookies.
 */
export function extractPresentedToken(req) {
  const authHeader = req.headers?.authorization;
  if (typeof authHeader === 'string' && authHeader.trim()) {
    const trimmed = authHeader.trim();
    const spaceIdx = trimmed.indexOf(' ');
    if (spaceIdx > 0) {
      const scheme = trimmed.slice(0, spaceIdx).toLowerCase();
      const value = trimmed.slice(spaceIdx + 1).trim();
      if ((scheme === 'bearer' || scheme === 'apikey') && value) {
        return { token: value, source: scheme };
      }
    }
  }

  const xApiKey = req.headers?.['x-api-key'];
  if (typeof xApiKey === 'string' && xApiKey.trim()) {
    return { token: xApiKey.trim(), source: 'x-api-key' };
  }

  const cookies = parseCookieHeader(req.headers?.cookie);
  if (cookies[SESSION_COOKIE_NAME]) {
    return { token: cookies[SESSION_COOKIE_NAME], source: 'cookie:session' };
  }
  if (cookies[API_KEY_COOKIE_NAME]) {
    return { token: cookies[API_KEY_COOKIE_NAME], source: 'cookie:api_key' };
  }

  return null;
}

/**
 * Determine whether the TCP peer address is loopback (or a local Unix socket).
 * Tailscale Serve proxies requests over localhost and injects trusted
 * `Tailscale-User-Login` headers — those MUST only be trusted from loopback.
 */
export function isLoopbackRemoteAddress(req) {
  const remote = req.socket?.remoteAddress;
  if (!remote) {
    // Unix domain sockets have no remote IP address.
    return Boolean(req.socket?.server?.address && typeof req.socket.server.address() === 'string');
  }
  return (
    remote === '127.0.0.1' ||
    remote === '::1' ||
    remote === '::ffff:127.0.0.1' ||
    remote.startsWith('127.')
  );
}

/**
 * Extract Tailscale Serve identity headers if trusted on loopback.
 */
export function extractTailscaleIdentity(req, opts = {}) {
  if (!opts.trustTailscaleHeaders) return null;
  if (!isLoopbackRemoteAddress(req)) return null;

  const login = req.headers?.['tailscale-user-login'];
  if (typeof login !== 'string' || !login.trim()) return null;

  const trimmedLogin = login.trim().toLowerCase();
  if (Array.isArray(opts.allowedTailscaleUsers) && opts.allowedTailscaleUsers.length > 0) {
    const allowed = opts.allowedTailscaleUsers.map((u) => String(u).trim().toLowerCase());
    if (!allowed.includes(trimmedLogin)) {
      return null;
    }
  }

  const displayName =
    typeof req.headers?.['tailscale-user-name'] === 'string' &&
    req.headers['tailscale-user-name'].trim()
      ? req.headers['tailscale-user-name'].trim()
      : trimmedLogin;

  return {
    login: trimmedLogin,
    displayName,
    profilePic:
      typeof req.headers?.['tailscale-user-profile-pic'] === 'string'
        ? req.headers['tailscale-user-profile-pic'].trim()
        : null,
  };
}

/**
 * Normalize a requested role, defaulting to 'operator'.
 */
export function normalizeRole(role, fallback = 'operator') {
  if (typeof role === 'string' && VALID_ROLES.has(role.trim().toLowerCase())) {
    return role.trim().toLowerCase();
  }
  return fallback;
}

/**
 * Return whether `principalRole` satisfies `requiredRole`.
 */
export function hasRole(principalRole, requiredRole) {
  const actual = ROLES[normalizeRole(principalRole, 'viewer')] ?? 0;
  const required = ROLES[normalizeRole(requiredRole, 'viewer')] ?? 0;
  return actual >= required;
}

/**
 * Build Set-Cookie header value for mobile/web session persistence.
 */
export function buildSessionCookie(token, { secure = false, maxAgeSeconds = 30 * 24 * 3600 } = {}) {
  const parts = [
    `${SESSION_COOKIE_NAME}=${encodeURIComponent(token)}`,
    'Path=/',
    'HttpOnly',
    'SameSite=Lax',
    `Max-Age=${maxAgeSeconds}`,
  ];
  if (secure) parts.push('Secure');
  return parts.join('; ');
}

/**
 * Build Set-Cookie header that clears session cookies on logout.
 */
export function buildClearSessionCookies() {
  return [
    `${SESSION_COOKIE_NAME}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0`,
    `${API_KEY_COOKIE_NAME}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0`,
  ];
}

/**
 * Build the AuthProfile JSON shape expected by stateset-console-mobile.
 */
export function buildAuthProfile(principal, serverMeta) {
  const role = normalizeRole(principal.role, 'operator');
  const roles = role === 'admin' ? ['admin', 'operator'] : [role];
  return {
    authenticated: true,
    orgId: serverMeta.serverId,
    userId: principal.id,
    apiKeyId: principal.id,
    roles,
    user: {
      id: principal.id,
      name: principal.name,
      role,
      clientType: principal.clientType || 'mobile',
      deviceLabel: principal.deviceLabel || principal.name,
      tailscaleLogin: principal.tailscaleLogin || null,
    },
    organization: {
      id: serverMeta.serverId,
      name: serverMeta.serverName,
      slug: serverMeta.serverSlug,
      mode: 'icommerce_server',
    },
  };
}
