import { cookies } from 'next/headers';
import type { NextRequest, NextResponse } from 'next/server';
import { AppError } from './errors';
import { isAdminAuthDisabled } from './admin-auth-config';
export {
  ADMIN_AUTH_DISABLE_FLAG,
  getBypassAdminUser,
  isAdminAuthDisabled,
} from './admin-auth-config';
import { getServerStateSetApiUrl } from '@/lib/stateset-api-url';

export const ADMIN_SESSION_COOKIE = 'stateset_admin_session';
const SESSION_MAX_AGE_SECONDS = 60 * 60 * 12;

function normalizeToken(token: string | null | undefined): string | null {
  if (typeof token !== 'string') return null;
  const trimmed = token.trim();
  return trimmed ? trimmed : null;
}

export function getServiceSessionToken(): string | null {
  return normalizeToken(process.env.STATESET_API_TOKEN);
}

export function extractBearerToken(authHeader: string | null): string | null {
  if (typeof authHeader !== 'string') return null;
  if (!authHeader.toLowerCase().startsWith('bearer ')) return null;
  return normalizeToken(authHeader.slice(7));
}

export function getRequestSessionToken(request: NextRequest): string | null {
  return (
    extractBearerToken(request.headers.get('Authorization')) ??
    normalizeToken(request.cookies.get(ADMIN_SESSION_COOKIE)?.value)
  );
}

export function requireRequestSessionToken(
  request: NextRequest,
  message: string = 'Authentication required',
): string {
  const token =
    getRequestSessionToken(request) ?? (isAdminAuthDisabled() ? getServiceSessionToken() : null);
  if (!token) {
    throw AppError.unauthorized(message);
  }
  return token;
}

export async function getServerSessionToken(): Promise<string | null> {
  const cookieStore = await cookies();
  return normalizeToken(cookieStore.get(ADMIN_SESSION_COOKIE)?.value);
}

export async function requireServerSessionToken(
  message: string = 'Authentication required',
): Promise<string> {
  const token = await getServerSessionToken();
  if (!token) {
    throw AppError.unauthorized(message);
  }
  return token;
}

/**
 * Auth guard for server actions. Requires a valid, upstream-verified admin
 * session cookie and throws `AppError.unauthorized` when missing, expired, or
 * forged — except in the auth-disabled dev mode, where it is skipped exactly
 * like the middleware bypass (`isAdminAuthDisabled()` is ignored in production).
 *
 * Returns the verified session token, or `null` when auth is disabled.
 */
export async function requireAdminSession(
  message: string = 'Authentication required',
): Promise<string | null> {
  if (isAdminAuthDisabled()) {
    return null;
  }
  const token = await requireServerSessionToken(message);
  const valid = await validateSessionToken(token);
  if (!valid) {
    throw AppError.unauthorized('Session expired or invalid');
  }
  return token;
}

export function setSessionCookie(response: NextResponse, token: string): NextResponse {
  response.cookies.set(ADMIN_SESSION_COOKIE, token, {
    httpOnly: true,
    secure: process.env.NODE_ENV === 'production',
    sameSite: 'lax',
    path: '/',
    maxAge: SESSION_MAX_AGE_SECONDS,
  });
  return response;
}

export function clearSessionCookie(response: NextResponse): NextResponse {
  response.cookies.set(ADMIN_SESSION_COOKIE, '', {
    httpOnly: true,
    secure: process.env.NODE_ENV === 'production',
    sameSite: 'lax',
    path: '/',
    maxAge: 0,
  });
  return response;
}

export function isAuthenticatedRequest(request: NextRequest): boolean {
  return Boolean(
    getRequestSessionToken(request) || (isAdminAuthDisabled() && getServiceSessionToken()),
  );
}

const ALLOWED_ADMIN_ROLES = new Set(['admin', 'owner']);

function hasDisallowedRole(candidate: Record<string, unknown>): boolean {
  if (!('role' in candidate) || candidate.role === undefined || candidate.role === null) {
    return false;
  }
  if (typeof candidate.role !== 'string') {
    return true;
  }
  return !ALLOWED_ADMIN_ROLES.has(candidate.role.trim().toLowerCase());
}

function isAuthenticatedSessionPayload(payload: unknown): boolean {
  if (!payload || typeof payload !== 'object' || Array.isArray(payload)) {
    return false;
  }
  const record = payload as Record<string, unknown>;
  if (record.authenticated === false) {
    return false;
  }
  const data =
    record.data && typeof record.data === 'object' && !Array.isArray(record.data)
      ? (record.data as Record<string, unknown>)
      : null;
  const candidate = record.user ?? data?.user ?? data ?? record;
  if (candidate && typeof candidate === 'object' && !Array.isArray(candidate)) {
    if (hasDisallowedRole(candidate as Record<string, unknown>)) {
      return false;
    }
  }
  if (hasDisallowedRole(record)) {
    return false;
  }
  if (record.authenticated === true) {
    return true;
  }
  if (!candidate || typeof candidate !== 'object' || Array.isArray(candidate)) {
    return false;
  }
  const id = (candidate as Record<string, unknown>).id;
  return typeof id === 'string' && id.trim().length > 0;
}

export async function validateSessionToken(token: string): Promise<boolean> {
  if (isAdminAuthDisabled()) {
    return true;
  }

  const normalized = normalizeToken(token);
  if (!normalized) {
    return false;
  }

  try {
    const response = await fetch(`${getServerStateSetApiUrl()}/api/auth/me`, {
      method: 'GET',
      headers: {
        'Content-Type': 'application/json',
        Authorization: `Bearer ${normalized}`,
      },
      cache: 'no-store',
      redirect: 'error',
      signal: AbortSignal.timeout(5_000),
    });
    if (!response.ok || typeof response.json !== 'function') {
      return false;
    }
    const payload: unknown = await response.json();
    return isAuthenticatedSessionPayload(payload);
  } catch {
    return false;
  }
}
