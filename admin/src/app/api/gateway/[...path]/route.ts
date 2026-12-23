/**
 * Catch-all proxy route: forwards /api/gateway/* to the CLI HTTP gateway.
 *
 * Uses GATEWAY_URL env var (default http://127.0.0.1:8080).
 * Path allowlist prevents use as an open proxy.
 */

import { NextRequest, NextResponse } from 'next/server';
import { withErrorHandler } from '@/lib/shared/with-error-handler';
import { AppError } from '@/lib/shared/errors';
import {
  isAdminAuthDisabled,
  requireRequestSessionToken,
  validateSessionToken,
} from '@/lib/shared/auth-session';
import { getRequestId } from '@/lib/shared/request-context';

const GATEWAY_URL = process.env.GATEWAY_URL || 'http://127.0.0.1:8080';
const GATEWAY_API_KEY = process.env.GATEWAY_API_KEY || '';

const ALLOWED_PREFIXES = [
  '/health',
  '/ready',
  '/metrics',
  '/plugins',
  '/commands',
  '/daemon',
  '/remote-access',
  '/heartbeat',
  '/voice/status',
  '/memory/stats',
];

function isAllowedPath(path: string): boolean {
  let decoded = path;
  for (let i = 0; i < 3; i++) {
    let next: string;
    try {
      next = decodeURIComponent(decoded);
    } catch {
      return false;
    }
    if (next === decoded) break;
    decoded = next;
  }
  if (/%[0-9a-f]{2}/i.test(decoded)) {
    return false;
  }
  if (
    path.includes('\\') ||
    decoded.includes('\\') ||
    path.includes('\0') ||
    decoded.includes('\0')
  ) {
    return false;
  }
  const normalizedRaw = path.replace(/\/+/g, '/').replace(/\/$/, '');
  const normalizedDecoded = decoded.replace(/\/+/g, '/').replace(/\/$/, '');
  if (normalizedRaw.includes('..') || normalizedDecoded.includes('..')) {
    return false;
  }
  return ALLOWED_PREFIXES.some(
    (prefix) =>
      (normalizedRaw === prefix || normalizedRaw.startsWith(prefix + '/')) &&
      (normalizedDecoded === prefix || normalizedDecoded.startsWith(prefix + '/')),
  );
}

async function proxyToGateway(request: NextRequest, path: string): Promise<NextResponse> {
  if (!isAdminAuthDisabled()) {
    const sessionToken = requireRequestSessionToken(request);
    const isValidSession = await validateSessionToken(sessionToken);
    if (!isValidSession) {
      throw AppError.unauthorized('Session expired');
    }
  }

  if (!isAllowedPath(path)) {
    throw AppError.forbidden(`Gateway path not allowed: ${path}`);
  }

  const gatewayBase = new URL(GATEWAY_URL);
  const url = new URL(path, gatewayBase);
  if (url.origin !== gatewayBase.origin || !isAllowedPath(url.pathname)) {
    throw AppError.forbidden(`Gateway path not allowed: ${path}`);
  }
  url.search = request.nextUrl.search;

  const headers: Record<string, string> = {
    'Content-Type': 'application/json',
  };
  if (GATEWAY_API_KEY) {
    headers['Authorization'] = `Bearer ${GATEWAY_API_KEY}`;
  }

  try {
    const response = await fetch(url.toString(), {
      method: request.method,
      headers,
      redirect: 'manual',
      signal: AbortSignal.timeout(10_000),
      ...(request.method !== 'GET' && request.method !== 'HEAD'
        ? { body: await request.text() }
        : {}),
    });

    const contentType = response.headers?.get?.('content-type') || '';
    if (contentType.startsWith('text/plain') && typeof response.text === 'function') {
      const text = await response.text();
      return new NextResponse(text, {
        status: response.status,
        headers: {
          'Content-Type': contentType,
          'Cache-Control': 'no-store',
        },
      });
    }

    let data: unknown;
    if (typeof response.text === 'function') {
      const rawText = await response.text();
      try {
        data = rawText ? JSON.parse(rawText) : null;
      } catch {
        data = { raw: rawText };
      }
    } else {
      data = await response.json();
    }

    return NextResponse.json(
      {
        success: response.ok,
        data,
        meta: {
          requestId: getRequestId(),
          timestamp: new Date().toISOString(),
        },
      },
      { status: response.status },
    );
  } catch (error) {
    if (
      typeof error === 'object' &&
      error !== null &&
      'name' in error &&
      (error as { name?: unknown }).name === 'TimeoutError'
    ) {
      throw new AppError('Gateway timeout', 504, 'GATEWAY_TIMEOUT');
    }
    throw new AppError(
      `Gateway unreachable: ${error instanceof Error ? error.message : 'Unknown error'}`,
      502,
      'GATEWAY_UNREACHABLE',
    );
  }
}

export const GET = withErrorHandler(
  async (request: NextRequest, context: { params: Promise<{ path: string[] }> }) => {
    const params = await context.params;
    const path = '/' + params.path.join('/');
    return proxyToGateway(request, path);
  },
);

export const POST = withErrorHandler(
  async (request: NextRequest, context: { params: Promise<{ path: string[] }> }) => {
    const params = await context.params;
    const path = '/' + params.path.join('/');
    return proxyToGateway(request, path);
  },
  { requireCsrf: true },
);
