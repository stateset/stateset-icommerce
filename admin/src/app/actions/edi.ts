'use server';

/**
 * EDI operations server actions (trading-partner document tracking).
 *
 * Every exported action is gated by `requireAdminSession()` — server actions
 * bypass the API middleware, so each one must enforce the admin session
 * itself (skipped in the auth-disabled dev mode, like middleware).
 *
 * Mutations (`previewOrCreateEdiDocument`, `transitionEdiDocumentStatus`) are
 * preview-first (`apply !== true` validates inputs and previews the planned
 * change without mutating the database). Committing (`apply: true`)
 * additionally enforces `requireFinanceActor()` so operator attribution always
 * comes from the verified admin session.
 */

import { z } from 'zod';
import {
  ediDocumentsApi,
  type EdiDirection,
  type EdiDocument,
  type EdiDocumentFilter,
  type EdiStatus,
  type EdiSummary,
} from '@/lib/embedded';
import { requireAdminSession } from '@/lib/shared/auth-session';
import { requireFinanceActor } from '@/lib/shared/finance-actor';

const TERMINAL_EDI_STATUSES = new Set<string>(['processed', 'acknowledged']);

function normalizeStatus(status: string): string {
  return status.trim().toLowerCase();
}

export async function getEdiDocuments(filter?: EdiDocumentFilter): Promise<EdiDocument[]> {
  await requireAdminSession();
  return ediDocumentsApi.list(filter);
}

export async function getEdiDocument(id: string): Promise<EdiDocument | null> {
  await requireAdminSession();
  if (typeof id !== 'string' || id.trim().length === 0) {
    throw new Error('id is required');
  }
  return ediDocumentsApi.get(id);
}

export async function getEdiSummary(): Promise<EdiSummary> {
  await requireAdminSession();
  return ediDocumentsApi.summary();
}

/** Documents + aggregate summary in one round trip for the operations page. */
export async function getEdiPageData(): Promise<{
  documents: EdiDocument[];
  summary: EdiSummary;
}> {
  await requireAdminSession();
  const [documents, summary] = await Promise.all([
    ediDocumentsApi.list(),
    ediDocumentsApi.summary(),
  ]);
  return { documents, summary };
}

// ============================================================================
// EDI — Preview-First Write Actions
// ============================================================================

const createEdiDocumentSchema = z.object({
  documentType: z
    .string()
    .trim()
    .min(1, 'Document type is required (e.g. 850, 855, 856, 810)')
    .max(32, 'Document type must be 32 characters or fewer'),
  direction: z.enum(['inbound', 'outbound']).default('inbound'),
  partner: z.string().trim().max(120, 'Partner must be 120 characters or fewer').optional(),
  reference: z.string().trim().max(120, 'Reference must be 120 characters or fewer').optional(),
  payload: z.string().max(65536, 'Payload must be 64 KiB or smaller').optional(),
  apply: z.boolean().optional(),
});

export type CreateEdiDocumentSubmission = z.input<typeof createEdiDocumentSchema>;

export interface CreateEdiDocumentActionResult {
  preview: boolean;
  documentType: string;
  direction: EdiDirection;
  partner?: string;
  reference?: string;
  hasPayload: boolean;
  payloadLength: number;
  initialStatus: EdiStatus;
  actor?: string;
  document?: EdiDocument;
}

/**
 * Preview or ingest/create an EDI document.
 *
 * Preview-first (`apply !== true`) validates inputs and reports payload
 * metadata without writing to the database.
 */
export async function previewOrCreateEdiDocument(
  input: CreateEdiDocumentSubmission,
): Promise<CreateEdiDocumentActionResult> {
  await requireAdminSession();
  const parsed = createEdiDocumentSchema.parse(input);
  const trimmedPayload = parsed.payload && parsed.payload.trim().length > 0 ? parsed.payload : undefined;

  const baseResult: CreateEdiDocumentActionResult = {
    preview: true,
    documentType: parsed.documentType,
    direction: parsed.direction,
    partner: parsed.partner || undefined,
    reference: parsed.reference || undefined,
    hasPayload: trimmedPayload !== undefined,
    payloadLength: trimmedPayload ? trimmedPayload.length : 0,
    initialStatus: 'pending',
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  const document = await ediDocumentsApi.create({
    documentType: parsed.documentType,
    direction: parsed.direction,
    partner: parsed.partner || undefined,
    reference: parsed.reference || undefined,
    payload: trimmedPayload,
  });

  return {
    ...baseResult,
    preview: false,
    actor,
    document,
  };
}

const transitionEdiDocumentStatusSchema = z
  .object({
    documentId: z.string().trim().min(1, 'documentId is required'),
    targetStatus: z.enum(['pending', 'sent', 'acknowledged', 'processed', 'error']),
    errorMessage: z.string().trim().max(500, 'Error message must be 500 characters or fewer').optional(),
    apply: z.boolean().optional(),
  })
  .superRefine((value, ctx) => {
    if (value.targetStatus === 'error' && (!value.errorMessage || value.errorMessage.length === 0)) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ['errorMessage'],
        message: 'An error message is required when transitioning an EDI document to error',
      });
    }
  });

export type TransitionEdiDocumentStatusSubmission = z.infer<typeof transitionEdiDocumentStatusSchema>;

export interface TransitionEdiDocumentStatusActionResult {
  preview: boolean;
  documentId: string;
  documentType: string;
  direction: string;
  partner?: string;
  reference?: string;
  currentStatus: string;
  targetStatus: EdiStatus;
  errorMessage?: string;
  actor?: string;
  document?: EdiDocument;
}

/**
 * Preview or apply an EDI document status transition (including requeuing
 * errored documents back to `pending`, marking sent/acknowledged/processed, or
 * flagging an error with detail).
 *
 * Refuses mutations on documents already in terminal status (`processed` or
 * `acknowledged`), matching the Rust repository invariant.
 */
export async function transitionEdiDocumentStatus(
  input: TransitionEdiDocumentStatusSubmission,
): Promise<TransitionEdiDocumentStatusActionResult> {
  await requireAdminSession();
  const parsed = transitionEdiDocumentStatusSchema.parse(input);

  const existing = await ediDocumentsApi.get(parsed.documentId);
  if (!existing) {
    throw new Error(`EDI document not found: ${parsed.documentId}`);
  }

  const currentStatus = normalizeStatus(existing.status);
  if (TERMINAL_EDI_STATUSES.has(currentStatus)) {
    throw new Error(`Cannot update an EDI document in terminal status ${existing.status}`);
  }

  const normalizedError =
    parsed.targetStatus === 'error' ? parsed.errorMessage || undefined : undefined;
  if (
    currentStatus === parsed.targetStatus &&
    (parsed.targetStatus !== 'error' || normalizedError === existing.errorMessage)
  ) {
    throw new Error(`EDI document ${existing.id} is already in status ${existing.status}`);
  }

  const baseResult: TransitionEdiDocumentStatusActionResult = {
    preview: true,
    documentId: existing.id,
    documentType: existing.documentType,
    direction: existing.direction,
    partner: existing.partner,
    reference: existing.reference,
    currentStatus: existing.status,
    targetStatus: parsed.targetStatus,
    errorMessage: normalizedError,
  };

  if (parsed.apply !== true) {
    return baseResult;
  }

  const actor = await requireFinanceActor();
  const document = await ediDocumentsApi.setStatus(
    existing.id,
    parsed.targetStatus,
    parsed.targetStatus === 'error' ? normalizedError : null,
  );

  return {
    ...baseResult,
    preview: false,
    actor,
    document,
  };
}
