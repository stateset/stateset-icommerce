import { NextRequest } from 'next/server';
import {
  withErrorHandler,
  parseJsonBody,
  UPSTREAM_TIMEOUT_MS,
} from '@/lib/shared/with-error-handler';
import { sendSuccess } from '@/lib/shared/response';
import { AppError } from '@/lib/shared/errors';
import { validateBody, forgotPasswordSchema } from '@/lib/shared/schemas';
import { getServerStateSetApiUrl } from '@/lib/stateset-api-url';

const API_URL = getServerStateSetApiUrl();

/**
 * POST /api/auth/forgot-password
 *
 * Request a password reset email.
 */
export const POST = withErrorHandler(
  async (request: NextRequest) => {
    const body = await parseJsonBody(request);
    const validation = validateBody(body, forgotPasswordSchema);
    if (!validation.success) {
      throw AppError.validationError(
        validation.errors.map((e) => `${e.field}: ${e.message}`).join('; '),
      );
    }

    await fetch(`${API_URL}/api/auth/forgot-password`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(validation.data),
      redirect: 'error',
      signal: AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
    });

    // Always return success to prevent email enumeration
    return sendSuccess({
      message: 'If an account exists with that email, a reset link has been sent.',
    });
  },
  { requireCsrf: true },
);
