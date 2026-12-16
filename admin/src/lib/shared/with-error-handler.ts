/**
 * API Route Error Handler Wrapper
 *
 * Wraps route handlers with consistent error handling, request context,
 * and structured logging. Supports SSE error mode for streaming endpoints.
 */

import { NextRequest, NextResponse } from 'next/server';
import { requestStore, generateRequestId, type RequestContext } from './request-context';
import { AppError, ValidationError } from './errors';
import { logger } from './logger';
import { sendError } from './response';
import { requireCsrf } from './csrf';

/** Default max request body size: 1MB */
const DEFAULT_MAX_BODY_SIZE = 1_048_576;
/** Default upstream HTTP request timeout: 10s */
export const UPSTREAM_TIMEOUT_MS = 10_000;
const SAFE_METHODS = new Set(['GET', 'HEAD', 'OPTIONS']);

/**
 * Parse a JSON request body, converting malformed JSON syntax errors into a
 * structured 400 BAD_REQUEST instead of an unhandled 500.
 */
export async function parseJsonBody<T = unknown>(request: NextRequest): Promise<T> {
  try {
    return (await request.json()) as T;
  } catch {
    throw AppError.badRequest('Invalid JSON body');
  }
}

function isTimeoutError(error: unknown): boolean {
  return (
    typeof error === 'object' &&
    error !== null &&
    'name' in error &&
    (error as { name?: unknown }).name === 'TimeoutError'
  );
}

function attachRequestId(response: NextResponse | Response, requestId: string): void {
  try {
    response.headers.set('X-Request-Id', requestId);
  } catch {
    // Some constructed Response instances have immutable headers.
  }
}

interface ErrorHandlerOptions {
  /** When true, sends errors as SSE events instead of JSON (for streaming endpoints) */
  sse?: boolean;
  /** Maximum allowed request body size in bytes (default: 1MB) */
  maxBodySize?: number;
  /** When true, validate CSRF token for state-changing requests */
  requireCsrf?: boolean;
}

type RouteParams = Record<string, string | string[]>;
type RouteContext<TParams extends RouteParams = RouteParams> = { params: Promise<TParams> };

type SimpleRouteHandler = (request: NextRequest) => Promise<NextResponse | Response>;

type ContextRouteHandler<TParams extends RouteParams = RouteParams> = (
  request: NextRequest,
  context: RouteContext<TParams>,
) => Promise<NextResponse | Response>;

type RouteHandler = SimpleRouteHandler | ContextRouteHandler<never>;
type SimpleWrappedRouteHandler = SimpleRouteHandler & ContextRouteHandler;
type WrappedRouteHandler = SimpleWrappedRouteHandler | ContextRouteHandler<never>;

async function requestBodyExceedsLimit(request: NextRequest, maxSize: number): Promise<boolean> {
  if (SAFE_METHODS.has(request.method.toUpperCase()) || !request.body) {
    return false;
  }

  const clone = request.clone();
  if (!clone.body) {
    return false;
  }

  const reader = clone.body.getReader();
  let total = 0;
  let exceeded = false;

  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) {
        return false;
      }

      total += value.byteLength;
      if (total > maxSize) {
        exceeded = true;
        return true;
      }
    }
  } finally {
    if (exceeded) {
      try {
        void reader.cancel();
      } catch {
        // Best-effort cleanup for the cloned request stream.
      }
    }
    reader.releaseLock();
  }
}

/**
 * Wrap an API route handler with error handling, request context, and logging.
 */
export function withErrorHandler(
  handler: SimpleRouteHandler,
  options?: ErrorHandlerOptions,
): SimpleWrappedRouteHandler;
export function withErrorHandler<TParams extends RouteParams>(
  handler: ContextRouteHandler<TParams>,
  options?: ErrorHandlerOptions,
): ContextRouteHandler<TParams>;
export function withErrorHandler(
  handler: RouteHandler,
  options: ErrorHandlerOptions = {},
): WrappedRouteHandler {
  return async (request: NextRequest, routeContext?: RouteContext) => {
    const requestId = generateRequestId();
    const startTime = Date.now();

    const reqContext: RequestContext = {
      requestId,
      startTime,
      path: request.nextUrl.pathname,
      method: request.method,
    };

    // Extract orgId from explicit header, then fall back to the
    // operator's active-org cookie (set by `<OrgSwitcher />`). This
    // is what carries the operator's scope through to upstream API
    // calls as `x-org-id` and into log entries via `request-context`.
    const authHeader = request.headers.get('Authorization');
    if (authHeader) {
      const headerOrg = request.headers.get('x-org-id');
      if (headerOrg) {
        reqContext.orgId = headerOrg;
      } else {
        const cookieOrg = request.cookies.get('stateset_active_org')?.value;
        if (cookieOrg && /^[A-Za-z0-9_.-]{1,128}$/.test(cookieOrg)) {
          reqContext.orgId = cookieOrg;
        }
      }
    }

    return requestStore.run(reqContext, async () => {
      try {
        if (options.requireCsrf) {
          const csrfResponse = await requireCsrf(request);
          if (csrfResponse) {
            csrfResponse.headers.set('X-Request-Id', requestId);
            return csrfResponse;
          }
        }

        // Enforce request body size limit
        const contentLength = request.headers.get('content-length');
        const maxSize = options.maxBodySize ?? DEFAULT_MAX_BODY_SIZE;
        const parsedLength = contentLength ? Number(contentLength.trim()) : NaN;
        if (Number.isFinite(parsedLength) && parsedLength > maxSize) {
          const tooLarge = sendError(
            413,
            `Request body exceeds maximum size of ${maxSize} bytes`,
            'PAYLOAD_TOO_LARGE',
          );
          attachRequestId(tooLarge, requestId);
          return tooLarge;
        }
        if (await requestBodyExceedsLimit(request, maxSize)) {
          const tooLarge = sendError(
            413,
            `Request body exceeds maximum size of ${maxSize} bytes`,
            'PAYLOAD_TOO_LARGE',
          );
          attachRequestId(tooLarge, requestId);
          return tooLarge;
        }

        logger.info('Request started', {
          path: reqContext.path,
          method: reqContext.method,
        });

        const response = await (
          handler as (
            request: NextRequest,
            context?: RouteContext,
          ) => Promise<NextResponse | Response>
        )(request, routeContext);

        const durationMs = Date.now() - startTime;
        logger.info('Request completed', {
          durationMs,
          status: response.status,
        });

        // Add request ID to response headers
        attachRequestId(response, requestId);

        return response;
      } catch (error) {
        const durationMs = Date.now() - startTime;

        if (error instanceof ValidationError) {
          logger.warn('Validation error', {
            durationMs,
            details: error.details,
          });

          if (options.sse) {
            return sseError(error.message, error.code, error.statusCode);
          }

          const errResponse = sendError(error.statusCode, error.message, error.code);
          attachRequestId(errResponse, requestId);
          return errResponse;
        }

        if (error instanceof AppError) {
          if (error.isOperational) {
            logger.warn('Operational error', {
              durationMs,
              code: error.code,
              statusCode: error.statusCode,
            });
          } else {
            logger.error('Non-operational error', {
              durationMs,
              code: error.code,
              statusCode: error.statusCode,
              stack: error.stack,
            });
          }

          if (options.sse) {
            return sseError(error.message, error.code, error.statusCode);
          }

          const errResponse = sendError(error.statusCode, error.message, error.code);
          attachRequestId(errResponse, requestId);
          return errResponse;
        }

        if (isTimeoutError(error)) {
          logger.warn('Upstream request timeout', {
            durationMs,
            path: reqContext.path,
          });

          if (options.sse) {
            return sseError('Upstream service timed out', 'UPSTREAM_TIMEOUT', 504);
          }

          const errResponse = sendError(504, 'Upstream service timed out', 'UPSTREAM_TIMEOUT');
          attachRequestId(errResponse, requestId);
          return errResponse;
        }

        // Unknown errors
        const message = error instanceof Error ? error.message : 'Internal server error';
        const stack = error instanceof Error ? error.stack : undefined;

        logger.error('Unhandled error', {
          durationMs,
          error: message,
          stack,
        });

        if (options.sse) {
          return sseError('Internal server error', 'INTERNAL_ERROR', 500);
        }

        const errResponse = sendError(500, 'Internal server error', 'INTERNAL_ERROR');
        attachRequestId(errResponse, requestId);
        return errResponse;
      }
    });
  };
}

/**
 * Send an error as an SSE event (for streaming endpoints where headers may already be sent).
 */
function sseError(message: string, code: string, _status: number): Response {
  const errorEvent = `event: error\ndata: ${JSON.stringify({ message, code })}\n\n`;
  return new Response(errorEvent, {
    headers: {
      'Content-Type': 'text/event-stream',
      'Cache-Control': 'no-cache',
      Connection: 'keep-alive',
    },
  });
}
