/**
 * Tests for GET /api/metrics endpoint
 *
 * @module tests/unit/api/metrics
 */

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { NextRequest } from 'next/server';

const mockFetch = vi.fn();

function createMetricsRequest(token?: string) {
  return new NextRequest('http://localhost:3000/api/metrics', {
    headers: token ? { Authorization: `Bearer ${token}` } : undefined,
  });
}

describe('GET /api/metrics', () => {
  beforeEach(() => {
    vi.stubGlobal('fetch', mockFetch);
    mockFetch.mockResolvedValue({
      ok: true,
      json: async () => ({ authenticated: true, user: { id: 'admin-1' } }),
    });
  });

  afterEach(() => {
    mockFetch.mockReset();
    vi.unstubAllGlobals();
    vi.unstubAllEnvs();
  });

  it('rejects unauthenticated requests with HTTP 401', async () => {
    const { GET } = await import('@/app/api/metrics/route');
    const response = await GET(createMetricsRequest());

    expect(response.status).toBe(401);
  });

  it('rejects invalid or forged session tokens with HTTP 401', async () => {
    mockFetch.mockResolvedValueOnce({
      ok: true,
      json: async () => ({ authenticated: false }),
    });
    const { GET } = await import('@/app/api/metrics/route');
    const response = await GET(createMetricsRequest('forged-token'));

    expect(response.status).toBe(401);
  });

  it('returns Prometheus text format for authenticated requests', async () => {
    const { GET } = await import('@/app/api/metrics/route');
    const response = await GET(createMetricsRequest('valid-token'));

    expect(response.headers.get('Content-Type')).toContain('text/plain');
  });

  it('returns HTTP 200', async () => {
    const { GET } = await import('@/app/api/metrics/route');
    const response = await GET(createMetricsRequest('valid-token'));

    expect(response.status).toBe(200);
  });

  it('sets no-cache headers', async () => {
    const { GET } = await import('@/app/api/metrics/route');
    const response = await GET(createMetricsRequest('valid-token'));

    const cacheControl = response.headers.get('Cache-Control');
    expect(cacheControl).toContain('no-cache');
    expect(cacheControl).toContain('no-store');
  });

  it('body contains app_info metric', async () => {
    const { GET } = await import('@/app/api/metrics/route');
    const response = await GET(createMetricsRequest('valid-token'));
    const body = await response.text();

    expect(body).toContain('app_info');
  });

  it('body contains http_requests_total metric family', async () => {
    const { GET } = await import('@/app/api/metrics/route');
    const response = await GET(createMetricsRequest('valid-token'));
    const body = await response.text();

    expect(body).toContain('# TYPE http_requests_total counter');
  });

  it('body contains process_uptime_seconds', async () => {
    const { GET } = await import('@/app/api/metrics/route');
    const response = await GET(createMetricsRequest('valid-token'));
    const body = await response.text();

    expect(body).toContain('process_uptime_seconds');
  });

  it('body contains active_loops_total', async () => {
    const { GET } = await import('@/app/api/metrics/route');
    const response = await GET(createMetricsRequest('valid-token'));
    const body = await response.text();

    expect(body).toContain('active_loops_total');
  });
});
