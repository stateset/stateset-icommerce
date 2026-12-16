/**
 * Tests for withErrorHandler middleware
 *
 * @module tests/unit/lib/with-error-handler
 */

import { describe, it, expect, vi } from 'vitest';
import { NextRequest, NextResponse } from 'next/server';
import { withErrorHandler, parseJsonBody } from '@/lib/shared/with-error-handler';
import { AppError } from '@/lib/shared/errors';
import { logger } from '@/lib/shared/logger';

function createMockRequest(options: {
  method?: string;
  path?: string;
  body?: string;
  contentLength?: string;
} = {}) {
  const { method = 'POST', path = '/api/test', body, contentLength } = options;
  const url = `http://localhost:3000${path}`;
  const headers = new Headers({ 'Content-Type': 'application/json' });
  if (contentLength) {
    headers.set('content-length', contentLength);
  }
  return new NextRequest(url, {
    method,
    headers,
    body: body ?? undefined,
  });
}

describe('withErrorHandler', () => {
  describe('body size limit', () => {
    it('rejects requests exceeding default 1MB limit', async () => {
      const handler = withErrorHandler(async () => {
        return NextResponse.json({ ok: true });
      });

      const request = createMockRequest({
        contentLength: '2000000', // 2MB
      });

      const response = await handler(request);
      const data = await response.json();

      expect(response.status).toBe(413);
      expect(data.error.code).toBe('PAYLOAD_TOO_LARGE');
    });

    it('rejects requests exceeding custom limit', async () => {
      const handler = withErrorHandler(
        async () => NextResponse.json({ ok: true }),
        { maxBodySize: 1024 } // 1KB
      );

      const request = createMockRequest({
        contentLength: '2048',
      });

      const response = await handler(request);
      expect(response.status).toBe(413);
    });

    it('allows requests within size limit', async () => {
      const handler = withErrorHandler(async () => {
        return NextResponse.json({ ok: true });
      });

      const request = createMockRequest({
        contentLength: '100',
        body: JSON.stringify({ test: true }),
      });

      const response = await handler(request);
      expect(response.status).toBe(200);
    });

    it('rejects requests whose actual body exceeds the limit without relying on content-length', async () => {
      const handler = withErrorHandler(
        async () => {
          return NextResponse.json({ ok: true });
        },
        { maxBodySize: 1024 }
      );

      const request = createMockRequest({
        body: 'x'.repeat(2_048),
      });

      const response = await handler(request);
      const data = await response.json();

      expect(response.status).toBe(413);
      expect(data.error.code).toBe('PAYLOAD_TOO_LARGE');
    });

    it('allows requests without content-length header', async () => {
      const handler = withErrorHandler(async () => {
        return NextResponse.json({ ok: true });
      });

      const request = createMockRequest({});

      const response = await handler(request);
      expect(response.status).toBe(200);
    });
  });

  describe('error handling', () => {
    it('catches AppError and returns structured response', async () => {
      const handler = withErrorHandler(async () => {
        throw AppError.notFound('Item not found');
      });

      const request = createMockRequest({ method: 'GET' });
      const response = await handler(request);
      const data = await response.json();

      expect(response.status).toBe(404);
      expect(data.success).toBe(false);
      expect(data.error.code).toBe('NOT_FOUND');
    });

    it('catches unknown errors and returns 500', async () => {
      const handler = withErrorHandler(async () => {
        throw new Error('unexpected');
      });

      const request = createMockRequest({ method: 'GET' });
      const response = await handler(request);
      const data = await response.json();

      expect(response.status).toBe(500);
      expect(data.error.code).toBe('INTERNAL_ERROR');
    });

    it('sets X-Request-Id header on success', async () => {
      const handler = withErrorHandler(async () => {
        return NextResponse.json({ ok: true });
      });

      const request = createMockRequest({ method: 'GET' });
      const response = await handler(request);

      expect(response.headers.get('X-Request-Id')).toMatch(/^req_/);
    });

    it('sets X-Request-Id and logs actual status for plain Response objects', async () => {
      const infoSpy = vi.spyOn(logger, 'info');
      const handler = withErrorHandler(async () => {
        return new Response('created', { status: 201 });
      });

      const request = createMockRequest({ method: 'POST' });
      const response = await handler(request);

      expect(response.status).toBe(201);
      expect(response.headers.get('X-Request-Id')).toMatch(/^req_/);
      expect(infoSpy).toHaveBeenCalledWith(
        'Request completed',
        expect.objectContaining({ status: 201 })
      );
      infoSpy.mockRestore();
    });

    it('maps TimeoutError to 504 UPSTREAM_TIMEOUT with X-Request-Id', async () => {
      const handler = withErrorHandler(async () => {
        throw new DOMException('Request timed out', 'TimeoutError');
      });

      const request = createMockRequest({ method: 'GET' });
      const response = await handler(request);
      const data = await response.json();

      expect(response.status).toBe(504);
      expect(data.error.code).toBe('UPSTREAM_TIMEOUT');
      expect(response.headers.get('X-Request-Id')).toMatch(/^req_/);
    });

    it('ignores non-numeric content-length when actual body is within limit', async () => {
      const handler = withErrorHandler(
        async () => NextResponse.json({ ok: true }),
        { maxBodySize: 1024 }
      );

      const request = createMockRequest({
        contentLength: 'not-a-number',
        body: JSON.stringify({ small: true }),
      });

      const response = await handler(request);
      expect(response.status).toBe(200);
    });

    it('parseJsonBody converts malformed JSON into 400 BAD_REQUEST', async () => {
      const handler = withErrorHandler(async (req) => {
        await parseJsonBody(req);
        return NextResponse.json({ ok: true });
      });

      const request = createMockRequest({
        method: 'POST',
        body: '{invalid-json',
      });

      const response = await handler(request);
      const data = await response.json();

      expect(response.status).toBe(400);
      expect(data.error.code).toBe('BAD_REQUEST');
    });
  });
});
