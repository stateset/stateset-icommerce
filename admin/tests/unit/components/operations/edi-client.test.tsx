// Component test for the Operations > EDI page client: summary cards,
// by-type breakdown, documents table, status filter, preview-first ingestion,
// and preview-first status transitions.

import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

const useEmbeddedDataMock = vi.fn();
vi.mock('@/hooks/use-embedded-data', () => ({
  useEmbeddedData: (fetcher: () => Promise<unknown>, options?: unknown) =>
    useEmbeddedDataMock(fetcher, options),
}));

// Enumerate named exports explicitly (Proxy mocks hang vitest imports).
vi.mock('@/app/actions/edi', () => ({
  getEdiPageData: vi.fn(),
  previewOrCreateEdiDocument: vi.fn(),
  transitionEdiDocumentStatus: vi.fn(),
}));

import EdiClient from '@/components/operations/edi-client';
import { previewOrCreateEdiDocument, transitionEdiDocumentStatus } from '@/app/actions/edi';

afterEach(() => {
  vi.clearAllMocks();
});

const doc = (overrides: Partial<Record<string, unknown>>) => ({
  id: 'edi_1',
  documentType: '850',
  direction: 'inbound',
  status: 'processed',
  partner: 'ACME-RETAIL',
  reference: 'PO-7000',
  createdAt: '2026-07-01T00:00:00.000Z',
  updatedAt: '2026-07-01T00:00:00.000Z',
  ...overrides,
});

const data = {
  documents: [
    doc({ id: 'edi_1', documentType: '850', direction: 'inbound', status: 'processed' }),
    doc({
      id: 'edi_2',
      documentType: '856',
      direction: 'outbound',
      status: 'error',
      partner: 'NORTHWIND',
      reference: 'PO-7001',
      errorMessage: 'Missing mandatory segment: BEG',
    }),
  ],
  summary: {
    total: 2,
    byStatus: [
      { key: 'error', count: 1 },
      { key: 'processed', count: 1 },
    ],
    byType: [
      { key: '850', count: 1 },
      { key: '856', count: 1 },
    ],
  },
};

describe('EdiClient', () => {
  it('renders summary cards, by-type breakdown, and the documents table', () => {
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null });
    render(<EdiClient />);

    expect(screen.getByText('EDI Documents')).toBeInTheDocument();
    expect(screen.getByText('Total')).toBeInTheDocument();
    expect(screen.getByTestId('edi-type-850')).toHaveTextContent('Purchase Order');
    expect(screen.getByTestId('edi-type-856')).toHaveTextContent('Advance Ship Notice');
    expect(screen.getByText('ACME-RETAIL')).toBeInTheDocument();
    expect(screen.getByText('NORTHWIND')).toBeInTheDocument();
    expect(screen.getByText('Missing mandatory segment: BEG')).toBeInTheDocument();
    expect(screen.getByText('Documents (2)')).toBeInTheDocument();
    expect(screen.getByText('Terminal')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Requeue' })).toBeInTheDocument();
  });

  it('filters documents by status', () => {
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null });
    render(<EdiClient />);

    fireEvent.change(screen.getByLabelText('Filter EDI documents by status'), {
      target: { value: 'error' },
    });

    expect(screen.getByText('NORTHWIND')).toBeInTheDocument();
    expect(screen.queryByText('ACME-RETAIL')).not.toBeInTheDocument();
    expect(screen.getByText('Documents (1)')).toBeInTheDocument();
  });

  it('supports preview-before-apply EDI document ingestion and refetches', async () => {
    const refetch = vi.fn().mockResolvedValue(undefined);
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null, refetch });
    vi.mocked(previewOrCreateEdiDocument)
      .mockResolvedValueOnce({
        preview: true,
        documentType: '850',
        direction: 'inbound',
        partner: 'GLOBEX',
        reference: 'PO-8800',
        hasPayload: false,
        payloadLength: 0,
        initialStatus: 'pending',
      })
      .mockResolvedValueOnce({
        preview: false,
        documentType: '850',
        direction: 'inbound',
        partner: 'GLOBEX',
        reference: 'PO-8800',
        hasPayload: false,
        payloadLength: 0,
        initialStatus: 'pending',
        actor: 'admin_edi_1',
        document: doc({ id: 'edi_new', partner: 'GLOBEX', reference: 'PO-8800', status: 'pending' }),
      });

    render(<EdiClient />);

    fireEvent.change(screen.getByLabelText('Trading partner'), { target: { value: 'GLOBEX' } });
    fireEvent.change(screen.getByLabelText('EDI reference'), { target: { value: 'PO-8800' } });
    fireEvent.click(screen.getByRole('button', { name: 'Preview Ingest' }));

    await waitFor(() => {
      expect(screen.getByTestId('edi-create-preview')).toBeInTheDocument();
    });
    expect(previewOrCreateEdiDocument).toHaveBeenCalledWith(
      expect.objectContaining({ documentType: '850', direction: 'inbound', partner: 'GLOBEX', apply: false }),
    );

    fireEvent.click(screen.getByRole('button', { name: 'Apply & Ingest' }));

    await waitFor(() => {
      expect(refetch).toHaveBeenCalledTimes(1);
    });
    expect(previewOrCreateEdiDocument).toHaveBeenLastCalledWith(
      expect.objectContaining({ documentType: '850', direction: 'inbound', partner: 'GLOBEX', apply: true }),
    );
  });

  it('supports preview-before-apply requeuing an errored EDI document', async () => {
    const refetch = vi.fn().mockResolvedValue(undefined);
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null, refetch });
    vi.mocked(transitionEdiDocumentStatus)
      .mockResolvedValueOnce({
        preview: true,
        documentId: 'edi_2',
        documentType: '856',
        direction: 'outbound',
        partner: 'NORTHWIND',
        reference: 'PO-7001',
        currentStatus: 'error',
        targetStatus: 'pending',
      })
      .mockResolvedValueOnce({
        preview: false,
        documentId: 'edi_2',
        documentType: '856',
        direction: 'outbound',
        partner: 'NORTHWIND',
        reference: 'PO-7001',
        currentStatus: 'error',
        targetStatus: 'pending',
        actor: 'admin_edi_1',
      });

    render(<EdiClient />);

    fireEvent.click(screen.getByRole('button', { name: 'Requeue' }));

    await waitFor(() => {
      expect(screen.getByTestId('edi-transition-preview')).toBeInTheDocument();
    });
    expect(transitionEdiDocumentStatus).toHaveBeenCalledWith({
      documentId: 'edi_2',
      targetStatus: 'pending',
      errorMessage: undefined,
      apply: false,
    });

    fireEvent.click(screen.getByRole('button', { name: 'Apply Status Change' }));

    await waitFor(() => {
      expect(refetch).toHaveBeenCalledTimes(1);
    });
    expect(transitionEdiDocumentStatus).toHaveBeenLastCalledWith({
      documentId: 'edi_2',
      targetStatus: 'pending',
      errorMessage: undefined,
      apply: true,
    });
  });

  it('renders the empty state when the engine has no EDI documents', () => {
    useEmbeddedDataMock.mockReturnValue({
      data: { documents: [], summary: { total: 0, byStatus: [], byType: [] } },
      isLoading: false,
      error: null,
    });
    render(<EdiClient />);

    expect(screen.getByText(/No EDI documents yet/)).toBeInTheDocument();
  });

  it('renders the error card on hook failure', () => {
    useEmbeddedDataMock.mockReturnValue({
      data: undefined,
      isLoading: false,
      error: new Error('x'),
    });
    render(<EdiClient />);

    expect(screen.getByText('Failed to load EDI documents')).toBeInTheDocument();
  });
});
