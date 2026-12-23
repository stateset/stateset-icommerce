/**
 * Tests for the EDI operations server actions.
 *
 * Server actions bypass the API middleware, so every exported action in
 * `@/app/actions/edi` must enforce the admin session itself via
 * `requireAdminSession()`. Write actions (`previewOrCreateEdiDocument`,
 * `transitionEdiDocumentStatus`) are preview-first and require `apply: true` +
 * `requireFinanceActor()` before mutating the embedded engine.
 *
 * @module tests/unit/app/actions/edi
 */

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
vi.mock('server-only', () => ({}));
import { ADMIN_SESSION_COOKIE } from '@/lib/shared/auth-session';

// Mock next/headers cookies() — must be before imports
const cookieStore = vi.hoisted(() => new Map<string, { value: string }>());
vi.mock('next/headers', () => ({
  cookies: vi.fn(() =>
    Promise.resolve({
      get: (name: string) => cookieStore.get(name),
      set: (name: string, value: string, _opts?: unknown) => {
        cookieStore.set(name, { value });
      },
      delete: (name: string) => {
        cookieStore.delete(name);
      },
    }),
  ),
}));

vi.mock('@/lib/shared/finance-actor', () => ({
  requireFinanceActor: vi.fn().mockResolvedValue('admin_edi_1'),
}));

// Mock the embedded engine wrappers. Enumerate named exports explicitly
// (a Proxy-based mock makes the module look thenable and hangs the import).
vi.mock('@/lib/embedded', () => ({
  ediDocumentsApi: {
    list: vi.fn().mockResolvedValue([]),
    get: vi.fn().mockResolvedValue(null),
    create: vi.fn().mockResolvedValue({
      id: 'edi_created_1',
      documentType: '850',
      direction: 'inbound',
      status: 'pending',
      partner: 'ACME-RETAIL',
      reference: 'PO-9001',
      createdAt: '2026-07-20T00:00:00.000Z',
      updatedAt: '2026-07-20T00:00:00.000Z',
    }),
    setStatus: vi.fn().mockResolvedValue({
      id: 'edi_err_1',
      documentType: '856',
      direction: 'outbound',
      status: 'pending',
      partner: 'NORTHWIND',
      reference: 'PO-7001',
      createdAt: '2026-07-01T00:00:00.000Z',
      updatedAt: '2026-07-20T00:00:00.000Z',
    }),
    summary: vi.fn().mockResolvedValue({ total: 0, byStatus: [], byType: [] }),
  },
}));

import {
  getEdiDocuments,
  getEdiDocument,
  getEdiSummary,
  getEdiPageData,
  previewOrCreateEdiDocument,
  transitionEdiDocumentStatus,
} from '@/app/actions/edi';
import { ediDocumentsApi } from '@/lib/embedded';
import { requireFinanceActor } from '@/lib/shared/finance-actor';

beforeEach(() => {
  cookieStore.clear();
  vi.clearAllMocks();
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
});

const UNAUTHORIZED = { statusCode: 401, code: 'UNAUTHORIZED' };

describe('edi actions auth guard', () => {
  describe('without a session', () => {
    it('rejects every EDI read and write and never reaches the embedded engine', async () => {
      await expect(getEdiDocuments()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getEdiDocument('edi_1')).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getEdiSummary()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(getEdiPageData()).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        previewOrCreateEdiDocument({ documentType: '850', direction: 'inbound', apply: true }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      await expect(
        transitionEdiDocumentStatus({ documentId: 'edi_1', targetStatus: 'pending', apply: true }),
      ).rejects.toMatchObject(UNAUTHORIZED);
      expect(ediDocumentsApi.list).not.toHaveBeenCalled();
      expect(ediDocumentsApi.get).not.toHaveBeenCalled();
      expect(ediDocumentsApi.create).not.toHaveBeenCalled();
      expect(ediDocumentsApi.setStatus).not.toHaveBeenCalled();
      expect(ediDocumentsApi.summary).not.toHaveBeenCalled();
    });
  });

  describe('with a valid session cookie', () => {
    beforeEach(() => {
      cookieStore.set(ADMIN_SESSION_COOKIE, { value: 'test-session-token' });
      vi.stubGlobal(
        'fetch',
        vi.fn().mockResolvedValue({
          ok: true,
          json: async () => ({ authenticated: true, user: { id: 'admin-1', role: 'admin' } }),
        }),
      );
    });

    it('passes the filter through to the list API', async () => {
      await expect(getEdiDocuments()).resolves.toEqual([]);
      expect(ediDocumentsApi.list).toHaveBeenCalledWith(undefined);

      await getEdiDocuments({ status: 'error', documentType: '850' });
      expect(ediDocumentsApi.list).toHaveBeenCalledWith({ status: 'error', documentType: '850' });
    });

    it('rejects an empty document id before touching the engine', async () => {
      await expect(getEdiDocument('   ')).rejects.toThrow(/required/);
      expect(ediDocumentsApi.get).not.toHaveBeenCalled();
      await getEdiDocument('edi_1');
      expect(ediDocumentsApi.get).toHaveBeenCalledWith('edi_1');
    });

    it('aggregates documents + summary for the operations page', async () => {
      const result = await getEdiPageData();
      expect(result).toEqual({
        documents: [],
        summary: { total: 0, byStatus: [], byType: [] },
      });
      expect(ediDocumentsApi.list).toHaveBeenCalled();
      expect(ediDocumentsApi.summary).toHaveBeenCalled();
    });

    it('previews EDI document ingestion without calling create or requireFinanceActor', async () => {
      const preview = await previewOrCreateEdiDocument({
        documentType: '850',
        direction: 'inbound',
        partner: 'ACME-RETAIL',
        reference: 'PO-9001',
        payload: 'ISA*00*TEST~',
        apply: false,
      });

      expect(preview).toEqual({
        preview: true,
        documentType: '850',
        direction: 'inbound',
        partner: 'ACME-RETAIL',
        reference: 'PO-9001',
        hasPayload: true,
        payloadLength: 12,
        initialStatus: 'pending',
      });
      expect(ediDocumentsApi.create).not.toHaveBeenCalled();
      expect(requireFinanceActor).not.toHaveBeenCalled();
    });

    it('commits EDI document ingestion when apply is true and attributes actor from session', async () => {
      const applied = await previewOrCreateEdiDocument({
        documentType: '850',
        direction: 'inbound',
        partner: 'ACME-RETAIL',
        reference: 'PO-9001',
        apply: true,
      });

      expect(applied.preview).toBe(false);
      expect(applied.actor).toBe('admin_edi_1');
      expect(applied.document?.id).toBe('edi_created_1');
      expect(requireFinanceActor).toHaveBeenCalledTimes(1);
      expect(ediDocumentsApi.create).toHaveBeenCalledWith({
        documentType: '850',
        direction: 'inbound',
        partner: 'ACME-RETAIL',
        reference: 'PO-9001',
        payload: undefined,
      });
    });

    it('previews and applies requeuing an errored EDI document back to pending', async () => {
      vi.mocked(ediDocumentsApi.get).mockResolvedValue({
        id: 'edi_err_1',
        documentType: '856',
        direction: 'outbound',
        status: 'error',
        partner: 'NORTHWIND',
        reference: 'PO-7001',
        errorMessage: 'Missing mandatory segment: BEG',
        createdAt: '2026-07-01T00:00:00.000Z',
        updatedAt: '2026-07-01T00:00:00.000Z',
      });

      const preview = await transitionEdiDocumentStatus({
        documentId: 'edi_err_1',
        targetStatus: 'pending',
        apply: false,
      });
      expect(preview.preview).toBe(true);
      expect(preview.currentStatus).toBe('error');
      expect(preview.targetStatus).toBe('pending');
      expect(ediDocumentsApi.setStatus).not.toHaveBeenCalled();

      const applied = await transitionEdiDocumentStatus({
        documentId: 'edi_err_1',
        targetStatus: 'pending',
        apply: true,
      });
      expect(applied.preview).toBe(false);
      expect(applied.actor).toBe('admin_edi_1');
      expect(ediDocumentsApi.setStatus).toHaveBeenCalledWith('edi_err_1', 'pending', null);
    });

    it('rejects transitions on terminal (processed/acknowledged) documents', async () => {
      vi.mocked(ediDocumentsApi.get).mockResolvedValue({
        id: 'edi_done_1',
        documentType: '850',
        direction: 'inbound',
        status: 'processed',
        partner: 'ACME-RETAIL',
        reference: 'PO-7000',
        createdAt: '2026-07-01T00:00:00.000Z',
        updatedAt: '2026-07-01T00:00:00.000Z',
      });

      await expect(
        transitionEdiDocumentStatus({
          documentId: 'edi_done_1',
          targetStatus: 'pending',
          apply: false,
        }),
      ).rejects.toThrow(/terminal status processed/);
      expect(ediDocumentsApi.setStatus).not.toHaveBeenCalled();
    });

    it('requires an error message when transitioning an EDI document to error', async () => {
      await expect(
        transitionEdiDocumentStatus({
          documentId: 'edi_1',
          targetStatus: 'error',
          apply: false,
        }),
      ).rejects.toThrow(/error message is required/i);
      expect(ediDocumentsApi.get).not.toHaveBeenCalled();
    });
  });

  describe('when admin auth is disabled (dev mode)', () => {
    it('skips the session requirement, mirroring the middleware bypass', async () => {
      vi.stubEnv('STATESET_ADMIN_DISABLE_AUTH', 'true');
      await expect(getEdiSummary()).resolves.toEqual({ total: 0, byStatus: [], byType: [] });
      expect(ediDocumentsApi.summary).toHaveBeenCalled();
    });

    it('still requires a session in production even with the flag set', async () => {
      vi.stubEnv('NODE_ENV', 'production');
      vi.stubEnv('STATESET_ADMIN_DISABLE_AUTH', 'true');
      await expect(getEdiSummary()).rejects.toMatchObject(UNAUTHORIZED);
      expect(ediDocumentsApi.summary).not.toHaveBeenCalled();
    });
  });
});
