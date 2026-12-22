import { NextRequest } from 'next/server';
import { withErrorHandler } from '@/lib/shared/with-error-handler';
import { AppError } from '@/lib/shared/errors';
import {
  getRequestSessionToken,
  getServiceSessionToken,
  isAdminAuthDisabled,
  validateSessionToken,
} from '@/lib/shared/auth-session';
import { ACTIVE_ORG_COOKIE } from '@/lib/shared/active-org';
import { getServerStateSetApiUrl } from '@/lib/stateset-api-url';

export const runtime = 'nodejs';
export const dynamic = 'force-dynamic';

const SAFE_TENANT_RE = /^[A-Za-z0-9_-]{1,64}$/;
const SAFE_FILTER_RE = /^[A-Za-z0-9_.*:-]{1,128}$/;

/**
 * Normalize an upstream SSE chunk so browser `EventSource.onmessage` receives
 * domain JSON events reliably (stateset-http emits named `event: <type>` lines
 * while also carrying `"type"` inside `data: {...}`). Preserves `id:` lines and
 * keeps `event: stream_reset` intact so clients detect replay-buffer gaps.
 */
export function normalizeSseFrameBlock(block: string): string {
  const lines = block.split(/\r?\n/);
  const kept: string[] = [];
  for (const line of lines) {
    if (line.startsWith('event:')) {
      const eventName = line.slice('event:'.length).trim();
      if (eventName === 'stream_reset' || eventName === 'error') {
        kept.push(line);
      }
      // Drop domain-named `event: <type>` lines so EventSource.onmessage fires.
      continue;
    }
    kept.push(line);
  }
  return kept.join('\n');
}

export function createSseNormalizerTransform(): TransformStream<Uint8Array, Uint8Array> {
  const decoder = new TextDecoder();
  const encoder = new TextEncoder();
  let buffer = '';

  return new TransformStream<Uint8Array, Uint8Array>({
    transform(chunk, controller) {
      buffer += decoder.decode(chunk, { stream: true });
      const parts = buffer.split(/\r?\n\r?\n/);
      buffer = parts.pop() ?? '';
      for (const block of parts) {
        const normalized = normalizeSseFrameBlock(block);
        if (normalized.trim().length > 0) {
          controller.enqueue(encoder.encode(`${normalized}\n\n`));
        }
      }
    },
    flush(controller) {
      const tail = buffer + decoder.decode();
      if (tail.trim().length > 0) {
        const normalized = normalizeSseFrameBlock(tail);
        if (normalized.trim().length > 0) {
          controller.enqueue(encoder.encode(`${normalized}\n\n`));
        }
      }
    },
  });
}

/**
 * GET /api/events/stream
 *
 * Authenticated same-origin SSE proxy to `stateset-http`'s `/api/v1/events/stream`.
 * Forwards `Last-Event-ID`, `filter`, `last_event_id`, `Authorization`, and `x-tenant-id`.
 */
export const GET = withErrorHandler(async (request: NextRequest) => {
  const authDisabled = isAdminAuthDisabled();
  const token = getRequestSessionToken(request) ?? (authDisabled ? getServiceSessionToken() : null);

  if (!token) {
    if (authDisabled) {
      throw new AppError(
        'Live event stream requires STATESET_API_TOKEN when admin auth is disabled',
        503,
        'AUTH_DISABLED_NO_SERVICE_TOKEN',
      );
    }
    throw AppError.unauthorized('Authentication required');
  }

  if (!authDisabled) {
    const valid = await validateSessionToken(token);
    if (!valid) {
      throw AppError.unauthorized('Session expired or insufficient privileges');
    }
  }

  const upstreamUrl = new URL(`${getServerStateSetApiUrl()}/api/v1/events/stream`);
  const filter = request.nextUrl.searchParams.get('filter')?.trim();
  if (filter) {
    if (!SAFE_FILTER_RE.test(filter)) {
      throw AppError.badRequest('Invalid event filter parameter');
    }
    upstreamUrl.searchParams.set('filter', filter);
  }
  const lastEventIdParam = request.nextUrl.searchParams.get('last_event_id')?.trim();
  if (lastEventIdParam) {
    if (!/^\d{1,20}$/.test(lastEventIdParam)) {
      throw AppError.badRequest('Invalid last_event_id parameter');
    }
    upstreamUrl.searchParams.set('last_event_id', lastEventIdParam);
  }

  const headers: Record<string, string> = {
    Accept: 'text/event-stream',
    Authorization: `Bearer ${token}`,
  };
  const lastEventIdHeader = request.headers.get('Last-Event-ID')?.trim();
  if (lastEventIdHeader && /^\d{1,20}$/.test(lastEventIdHeader)) {
    headers['Last-Event-ID'] = lastEventIdHeader;
  }
  const tenantId =
    request.headers.get('x-org-id')?.trim() ??
    request.cookies.get(ACTIVE_ORG_COOKIE)?.value?.trim();
  if (tenantId && SAFE_TENANT_RE.test(tenantId)) {
    headers['x-tenant-id'] = tenantId;
  }

  const upstream = await fetch(upstreamUrl.toString(), {
    method: 'GET',
    headers,
    cache: 'no-store',
    redirect: 'error',
    signal: request.signal,
  });

  if (!upstream.ok || !upstream.body) {
    if (upstream.status === 401 || upstream.status === 403) {
      throw AppError.unauthorized('Upstream event stream rejected credentials');
    }
    throw new AppError(
      `Upstream event stream failed: ${upstream.status}`,
      upstream.status || 502,
      'UPSTREAM_ERROR',
    );
  }

  const stream = upstream.body.pipeThrough(createSseNormalizerTransform());
  return new Response(stream, {
    status: 200,
    headers: {
      'Content-Type': 'text/event-stream; charset=utf-8',
      'Cache-Control': 'no-cache, no-transform',
      Connection: 'keep-alive',
      'X-Accel-Buffering': 'no',
    },
  });
});
