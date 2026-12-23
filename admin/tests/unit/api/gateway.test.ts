import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  createMockRequest,
  createSessionCookieRequest,
  expectError,
  expectSuccess,
} from '../../helpers/api-test-utils';

vi.mock('@/lib/shared/request-context', () => {
  const { AsyncLocalStorage } = require('async_hooks');
  const store = new AsyncLocalStorage();
  return {
    requestStore: store,
    getRequestContext: () => store.getStore() ?? { requestId: 'req_test', startTime: Date.now() },
    getRequestId: () => store.getStore()?.requestId ?? 'req_test',
    generateRequestId: () => 'req_test_generated',
  };
});

const mockFetch = vi.fn();

beforeEach(() => {
  vi.stubGlobal('fetch', mockFetch);
  vi.stubEnv('STATESET_API_URL', 'https://api.sandbox.stateset.app');
  vi.stubEnv('GATEWAY_URL', 'http://127.0.0.1:8080');
  vi.stubEnv('GATEWAY_API_KEY', 'gateway-secret');
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
});

describe('GET /api/gateway/[...path]', () => {
  it('rejects anonymous access', async () => {
    const { GET } = await import('@/app/api/gateway/[...path]/route');

    const request = createMockRequest({
      url: 'http://localhost:3000/api/gateway/health',
    });

    const response = await GET(request, {
      params: Promise.resolve({ path: ['health'] } as any),
    });

    await expectError(response, 401, 'UNAUTHORIZED');
    expect(mockFetch).not.toHaveBeenCalled();
  });

  it('rejects a forged cookie when /api/auth/me returns HTTP 200 { authenticated: false }', async () => {
    mockFetch.mockImplementation(async (input: string) => {
      if (input === 'https://api.sandbox.stateset.app/api/auth/me') {
        return {
          ok: true,
          status: 200,
          json: async () => ({ authenticated: false }),
        };
      }
      throw new Error(`Should not proxy to gateway for unauthenticated session: ${input}`);
    });

    const { GET } = await import('@/app/api/gateway/[...path]/route');
    const request = createSessionCookieRequest({
      url: 'http://localhost:3000/api/gateway/health',
    });

    const response = await GET(request, {
      params: Promise.resolve({ path: ['health'] } as any),
    });

    await expectError(response, 401, 'UNAUTHORIZED');
    expect(mockFetch).toHaveBeenCalledTimes(1);
  });

  it('requires a valid admin session before proxying to the gateway', async () => {
    mockFetch.mockImplementation(async (input: string, init?: RequestInit) => {
      if (input === 'https://api.sandbox.stateset.app/api/auth/me') {
        expect(init?.headers).toMatchObject({
          Authorization: 'Bearer test-session-token',
        });
        return {
          ok: true,
          status: 200,
          json: async () => ({ user: { id: 'user-1' } }),
        };
      }

      if (input === 'http://127.0.0.1:8080/health') {
        expect(init?.headers).toMatchObject({
          'Content-Type': 'application/json',
          Authorization: 'Bearer gateway-secret',
        });
        return {
          ok: true,
          status: 200,
          json: async () => ({ status: 'ok' }),
        };
      }

      throw new Error(`Unexpected fetch: ${input}`);
    });

    const { GET } = await import('@/app/api/gateway/[...path]/route');

    const request = createSessionCookieRequest({
      url: 'http://localhost:3000/api/gateway/health',
    });

    const response = await GET(request, {
      params: Promise.resolve({ path: ['health'] } as any),
    });
    const body = await expectSuccess<{ status: string }>(response);

    expect(body.data).toEqual({ status: 'ok' });
    expect(mockFetch).toHaveBeenCalledTimes(2);
  });

  it('forwards query parameters to the gateway', async () => {
    mockFetch.mockImplementation(async (input: string, init?: RequestInit) => {
      if (input === 'https://api.sandbox.stateset.app/api/auth/me') {
        return {
          ok: true,
          status: 200,
          json: async () => ({ user: { id: 'user-1' } }),
        };
      }

      if (input === 'http://127.0.0.1:8080/commands?limit=10') {
        expect(init?.headers).toMatchObject({
          Authorization: 'Bearer gateway-secret',
        });
        return {
          ok: true,
          status: 200,
          json: async () => ({ commands: [] }),
        };
      }

      throw new Error(`Unexpected fetch: ${input}`);
    });

    const { GET } = await import('@/app/api/gateway/[...path]/route');

    const request = createSessionCookieRequest({
      url: 'http://localhost:3000/api/gateway/commands?limit=10',
    });

    const response = await GET(request, {
      params: Promise.resolve({ path: ['commands'] } as any),
    });
    const body = await expectSuccess<{ commands: unknown[] }>(response);

    expect(body.data).toEqual({ commands: [] });
    expect(mockFetch).toHaveBeenCalledTimes(2);
  });

  it('blocks percent-encoded and double-encoded path traversal attempts', async () => {
    mockFetch.mockImplementation(async (input: string) => {
      if (input === 'https://api.sandbox.stateset.app/api/auth/me') {
        return { ok: true, status: 200, json: async () => ({ user: { id: 'user-1' } }) };
      }
      throw new Error(`Unexpected gateway call: ${input}`);
    });

    const { GET } = await import('@/app/api/gateway/[...path]/route');

    for (const segments of [
      ['health', '%2e%2e', 'admin'],
      ['health', '%252e%252e', 'admin'],
      ['admin', 'secret'],
    ]) {
      const request = createSessionCookieRequest({
        url: `http://localhost:3000/api/gateway/${segments.join('/')}`,
      });
      const response = await GET(request, {
        params: Promise.resolve({ path: segments } as any),
      });
      await expectError(response, 403, 'FORBIDDEN');
    }
  });

  it('proxies Prometheus text/plain /metrics responses without crashing JSON parsing', async () => {
    const metricsPayload = '# HELP http_requests_total Total requests\nhttp_requests_total 42\n';

    mockFetch.mockImplementation(async (input: string) => {
      if (input === 'https://api.sandbox.stateset.app/api/auth/me') {
        return { ok: true, status: 200, json: async () => ({ user: { id: 'user-1' } }) };
      }
      if (input === 'http://127.0.0.1:8080/metrics') {
        return new Response(metricsPayload, {
          status: 200,
          headers: { 'Content-Type': 'text/plain; version=0.0.4' },
        });
      }
      throw new Error(`Unexpected fetch: ${input}`);
    });

    const { GET } = await import('@/app/api/gateway/[...path]/route');

    const request = createSessionCookieRequest({
      url: 'http://localhost:3000/api/gateway/metrics',
    });

    const response = await GET(request, {
      params: Promise.resolve({ path: ['metrics'] } as any),
    });

    expect(response.status).toBe(200);
    expect(response.headers.get('content-type')).toContain('text/plain');
    expect(response.headers.get('cache-control')).toBe('no-store');
    expect(await response.text()).toBe(metricsPayload);
  });

  it('falls back cleanly to { raw } when non-JSON body arrives on non-text/plain content-type', async () => {
    mockFetch.mockImplementation(async (input: string) => {
      if (input === 'https://api.sandbox.stateset.app/api/auth/me') {
        return { ok: true, status: 200, json: async () => ({ user: { id: 'user-1' } }) };
      }
      if (input === 'http://127.0.0.1:8080/health') {
        return new Response('<html>502 Bad Gateway</html>', {
          status: 502,
          headers: { 'Content-Type': 'text/html' },
        });
      }
      throw new Error(`Unexpected fetch: ${input}`);
    });

    const { GET } = await import('@/app/api/gateway/[...path]/route');

    const request = createSessionCookieRequest({
      url: 'http://localhost:3000/api/gateway/health',
    });

    const response = await GET(request, {
      params: Promise.resolve({ path: ['health'] } as any),
    });
    const body = await response.json();

    expect(response.status).toBe(502);
    expect(body.success).toBe(false);
    expect(body.data).toEqual({ raw: '<html>502 Bad Gateway</html>' });
  });

  it('maps gateway TimeoutError to 504 GATEWAY_TIMEOUT', async () => {
    mockFetch.mockImplementation(async (input: string) => {
      if (input === 'https://api.sandbox.stateset.app/api/auth/me') {
        return { ok: true, status: 200, json: async () => ({ user: { id: 'user-1' } }) };
      }
      const timeoutErr = new DOMException('The operation timed out.', 'TimeoutError');
      throw timeoutErr;
    });

    const { GET } = await import('@/app/api/gateway/[...path]/route');

    const request = createSessionCookieRequest({
      url: 'http://localhost:3000/api/gateway/health',
    });

    const response = await GET(request, {
      params: Promise.resolve({ path: ['health'] } as any),
    });
    await expectError(response, 504, 'GATEWAY_TIMEOUT');
  });
});
