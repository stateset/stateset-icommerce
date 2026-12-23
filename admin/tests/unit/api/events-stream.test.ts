import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { createMockRequest, createSessionCookieRequest } from '../../helpers/api-test-utils';
import { normalizeSseFrameBlock } from '@/app/api/events/stream/route';

vi.mock('@/lib/shared/request-context', () => {
  const { AsyncLocalStorage } = require('async_hooks');
  const store = new AsyncLocalStorage();
  return {
    requestStore: store,
    getRequestContext: () => store.getStore() ?? { requestId: 'req_sse', startTime: Date.now() },
    getRequestId: () => store.getStore()?.requestId ?? 'req_sse',
    generateRequestId: () => 'req_sse_gen',
  };
});

const mockFetch = vi.fn();

beforeEach(() => {
  vi.stubGlobal('fetch', mockFetch);
  vi.stubEnv('STATESET_API_URL', 'https://api.sandbox.stateset.app');
  vi.stubEnv('STATESET_API_TOKEN', '');
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
});

describe('GET /api/events/stream (Admin Live SSE Proxy)', () => {
  it('normalizes domain event frames for EventSource.onmessage while preserving id and stream_reset', () => {
    const domain = normalizeSseFrameBlock(
      'id: 42\nevent: order_created\ndata: {"type":"order_created","order_id":"ord-1"}',
    );
    expect(domain).toBe('id: 42\ndata: {"type":"order_created","order_id":"ord-1"}');

    const reset = normalizeSseFrameBlock(
      'event: stream_reset\ndata: {"type":"stream_reset","reason":"window rotated"}',
    );
    expect(reset).toContain('event: stream_reset');
  });

  it('rejects unauthenticated callers with 401 SSE error event', async () => {
    const { GET } = await import('@/app/api/events/stream/route');
    const req = createMockRequest({ url: 'http://localhost:3000/api/events/stream' });
    const res = await GET(req, undefined as any);
    expect(res.status).toBe(401);
    expect(mockFetch).not.toHaveBeenCalled();
  });

  it('validates session, forwards Last-Event-ID + x-tenant-id + filter, uses redirect: error, and normalizes frames', async () => {
    const encoder = new TextEncoder();
    const upstreamStream = new ReadableStream<Uint8Array>({
      start(controller) {
        controller.enqueue(
          encoder.encode(
            'id: 7\nevent: order_created\ndata: {"type":"order_created","id":"ord-7"}\n\n' +
              'event: stream_reset\ndata: {"type":"stream_reset","reason":"gap"}\n\n',
          ),
        );
        controller.close();
      },
    });

    mockFetch.mockImplementation(async (url: string, init?: RequestInit) => {
      if (url === 'https://api.sandbox.stateset.app/api/auth/me') {
        return {
          ok: true,
          status: 200,
          json: async () => ({ authenticated: true, user: { id: 'admin-1', role: 'admin' } }),
        };
      }
      if (url.startsWith('https://api.sandbox.stateset.app/api/v1/events/stream')) {
        expect(url).toContain('filter=order.*');
        expect(init?.redirect).toBe('error');
        expect(init?.headers).toMatchObject({
          Authorization: 'Bearer test-session-token',
          'Last-Event-ID': '5',
          'x-tenant-id': 'org_acme',
        });
        return new Response(upstreamStream, {
          status: 200,
          headers: { 'Content-Type': 'text/event-stream' },
        });
      }
      throw new Error(`Unexpected fetch URL: ${url}`);
    });

    const { GET } = await import('@/app/api/events/stream/route');
    const req = createSessionCookieRequest({
      url: 'http://localhost:3000/api/events/stream?filter=order.*',
      headers: {
        'Last-Event-ID': '5',
        'x-org-id': 'org_acme',
      },
    });

    const res = await GET(req, undefined as any);
    expect(res.status).toBe(200);
    expect(res.headers.get('Content-Type')).toContain('text/event-stream');
    const body = await res.text();
    expect(body).toContain('id: 7\ndata: {"type":"order_created","id":"ord-7"}\n\n');
    expect(body).not.toContain('event: order_created');
    expect(body).toContain('event: stream_reset');
  });
});
