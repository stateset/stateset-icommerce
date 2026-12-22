/**
 * GET /api/metrics
 *
 * Prometheus-compatible metrics endpoint.
 * Exposes: http_requests_total, http_request_duration_seconds, active_loops_total, app_info
 */

import { NextRequest, NextResponse } from 'next/server';
import { formatPrometheus } from '@/lib/shared/metrics';
import { withErrorHandler } from '@/lib/shared/with-error-handler';
import { AppError } from '@/lib/shared/errors';
import {
  isAdminAuthDisabled,
  requireRequestSessionToken,
  validateSessionToken,
} from '@/lib/shared/auth-session';

export const GET = withErrorHandler(async (request: NextRequest) => {
  if (!isAdminAuthDisabled()) {
    const token = requireRequestSessionToken(request);
    const valid = await validateSessionToken(token);
    if (!valid) {
      throw AppError.unauthorized('Session expired or invalid');
    }
  }

  const body = formatPrometheus();

  return new NextResponse(body, {
    status: 200,
    headers: {
      'Content-Type': 'text/plain; version=0.0.4; charset=utf-8',
      'Cache-Control': 'no-cache, no-store, must-revalidate',
    },
  });
});
