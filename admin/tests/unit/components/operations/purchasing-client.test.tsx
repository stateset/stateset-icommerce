// Component test for the Operations > Purchasing page client: purchase order
// table, supplier table, status filter, and preview-first write controls.

import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

const useEmbeddedDataMock = vi.fn();
vi.mock('@/hooks/use-embedded-data', () => ({
  useEmbeddedData: (fetcher: () => Promise<unknown>, options?: unknown) =>
    useEmbeddedDataMock(fetcher, options),
}));

// Enumerate named exports explicitly (Proxy mocks hang vitest imports).
vi.mock('@/app/actions/operations', () => ({
  getPurchasingPageData: vi.fn(),
  previewOrCreateSupplier: vi.fn(),
  previewOrCreatePurchaseOrder: vi.fn(),
  transitionPurchaseOrder: vi.fn(),
}));

import {
  previewOrCreatePurchaseOrder,
  previewOrCreateSupplier,
  transitionPurchaseOrder,
} from '@/app/actions/operations';
import PurchasingClient from '@/components/operations/purchasing-client';

afterEach(() => {
  vi.clearAllMocks();
});

const data = {
  purchaseOrders: [
    {
      id: 'po_1',
      poNumber: 'PO-7000',
      supplierId: 'sup_100',
      status: 'approved',
      subtotal: 1000,
      total: 1070,
      createdAt: '2026-07-01T00:00:00.000Z',
      updatedAt: '2026-07-02T00:00:00.000Z',
    },
    {
      id: 'po_2',
      poNumber: 'PO-7001',
      supplierId: 'sup_101',
      status: 'received',
      subtotal: 500,
      total: 535,
      createdAt: '2026-07-03T00:00:00.000Z',
      updatedAt: '2026-07-04T00:00:00.000Z',
    },
  ],
  suppliers: [
    {
      id: 'sup_100',
      name: 'Northwind Components',
      supplierCode: 'SUP-NWC',
      email: 'orders@northwind.example',
      phone: '+1-555-0110',
      isActive: true,
      createdAt: '2026-01-01T00:00:00.000Z',
    },
  ],
};

describe('PurchasingClient', () => {
  it('renders purchase orders and suppliers', () => {
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null });
    render(<PurchasingClient />);

    expect(screen.getByText('Purchasing')).toBeInTheDocument();
    expect(screen.getByText('PO-7000')).toBeInTheDocument();
    expect(screen.getByText('PO-7001')).toBeInTheDocument();
    // Supplier id resolved to a name on the PO row.
    expect(screen.getAllByText('Northwind Components').length).toBeGreaterThan(0);
    expect(screen.getByText('$1,070.00')).toBeInTheDocument();
    expect(screen.getByText('SUP-NWC')).toBeInTheDocument();
  });

  it('filters purchase orders by status', () => {
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null });
    render(<PurchasingClient />);

    fireEvent.change(screen.getByLabelText('Filter purchase orders by status'), {
      target: { value: 'received' },
    });

    expect(screen.getByText('PO-7001')).toBeInTheDocument();
    expect(screen.queryByText('PO-7000')).not.toBeInTheDocument();
  });

  it('runs preview-then-confirm flow for purchase order lifecycle transitions', async () => {
    const refetch = vi.fn().mockResolvedValue(undefined);
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null, refetch });
    vi.mocked(transitionPurchaseOrder)
      .mockResolvedValueOnce({
        preview: true,
        action: 'send',
        purchaseOrderId: 'po_1',
        poNumber: 'PO-7000',
        currentStatus: 'approved',
        targetStatus: 'sent',
        totalExact: '1070',
      })
      .mockResolvedValueOnce({
        preview: false,
        action: 'send',
        purchaseOrderId: 'po_1',
        poNumber: 'PO-7000',
        currentStatus: 'approved',
        targetStatus: 'sent',
        totalExact: '1070',
        actor: 'admin_ops_1',
      });

    render(<PurchasingClient />);
    fireEvent.click(screen.getByRole('button', { name: 'Send' }));

    await waitFor(() => {
      expect(screen.getByText(/Preview: send PO-7000/)).toBeInTheDocument();
    });
    expect(transitionPurchaseOrder).toHaveBeenNthCalledWith(1, {
      purchaseOrderId: 'po_1',
      action: 'send',
      apply: false,
    });

    fireEvent.click(screen.getByRole('button', { name: 'Confirm send' }));

    await waitFor(() => {
      expect(screen.getByRole('status')).toHaveTextContent('Updated PO-7000 to sent.');
    });
    expect(transitionPurchaseOrder).toHaveBeenNthCalledWith(2, {
      purchaseOrderId: 'po_1',
      action: 'send',
      apply: true,
    });
    expect(refetch).toHaveBeenCalledTimes(1);
  });

  it('runs preview-then-confirm flow for creating an exact-decimal purchase order', async () => {
    const refetch = vi.fn().mockResolvedValue(undefined);
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null, refetch });
    vi.mocked(previewOrCreatePurchaseOrder)
      .mockResolvedValueOnce({
        preview: true,
        supplierId: 'sup_100',
        supplierName: 'Northwind Components',
        currency: 'USD',
        lines: [
          {
            sku: 'SKU-200',
            name: 'Gear Kit',
            quantity: 4,
            unitCostExact: '12.50',
            lineTotalExact: '50.00',
          },
        ],
        estimatedTotalExact: '50.00',
      })
      .mockResolvedValueOnce({
        preview: false,
        supplierId: 'sup_100',
        supplierName: 'Northwind Components',
        currency: 'USD',
        lines: [
          {
            sku: 'SKU-200',
            name: 'Gear Kit',
            quantity: 4,
            unitCostExact: '12.50',
            lineTotalExact: '50.00',
          },
        ],
        estimatedTotalExact: '50.00',
        actor: 'admin_ops_1',
        purchaseOrder: {
          id: 'po_new_1',
          poNumber: 'PO-7099',
          supplierId: 'sup_100',
          status: 'draft',
          currency: 'USD',
          subtotal: 50,
          total: 50,
          subtotalExact: '50.00',
          totalExact: '50.00',
          createdAt: '2026-07-20T00:00:00.000Z',
          updatedAt: '2026-07-20T00:00:00.000Z',
        },
      });

    render(<PurchasingClient />);
    fireEvent.change(screen.getByLabelText('Purchase order item SKU'), {
      target: { value: 'SKU-200' },
    });
    fireEvent.change(screen.getByLabelText('Purchase order item name'), {
      target: { value: 'Gear Kit' },
    });
    fireEvent.change(screen.getByLabelText('Purchase order item quantity'), {
      target: { value: '4' },
    });
    fireEvent.change(screen.getByLabelText('Purchase order unit cost'), {
      target: { value: '12.50' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Preview purchase order' }));

    await waitFor(() => {
      expect(screen.getByText(/PO Preview · Northwind Components/)).toBeInTheDocument();
    });
    expect(previewOrCreatePurchaseOrder).toHaveBeenNthCalledWith(1, {
      supplierId: 'sup_100',
      currency: 'USD',
      notes: undefined,
      items: [{ sku: 'SKU-200', name: 'Gear Kit', quantity: 4, unitCostExact: '12.50' }],
      apply: false,
    });

    fireEvent.click(screen.getByRole('button', { name: 'Confirm create PO' }));
    await waitFor(() => {
      expect(screen.getByRole('status')).toHaveTextContent('Created PO-7099 ($50.00).');
    });
    expect(previewOrCreatePurchaseOrder).toHaveBeenNthCalledWith(2, {
      supplierId: 'sup_100',
      currency: 'USD',
      notes: undefined,
      items: [{ sku: 'SKU-200', name: 'Gear Kit', quantity: 4, unitCostExact: '12.50' }],
      apply: true,
    });
    expect(refetch).toHaveBeenCalledTimes(1);
  });

  it('runs preview-then-confirm flow for registering a supplier', async () => {
    const refetch = vi.fn().mockResolvedValue(undefined);
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null, refetch });
    vi.mocked(previewOrCreateSupplier)
      .mockResolvedValueOnce({
        preview: true,
        name: 'Pacific Precision Co',
        supplierCode: 'SUP-PPC',
      })
      .mockResolvedValueOnce({
        preview: false,
        name: 'Pacific Precision Co',
        supplierCode: 'SUP-PPC',
        actor: 'admin_ops_1',
        supplier: {
          id: 'sup_200',
          name: 'Pacific Precision Co',
          supplierCode: 'SUP-PPC',
          isActive: true,
          createdAt: '2026-07-20T00:00:00.000Z',
        },
      });

    render(<PurchasingClient />);
    fireEvent.change(screen.getByLabelText('Supplier name'), {
      target: { value: 'Pacific Precision Co' },
    });
    fireEvent.change(screen.getByLabelText('Supplier code'), {
      target: { value: 'SUP-PPC' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Preview supplier' }));

    await waitFor(() => {
      expect(screen.getByText('Supplier Preview · Pacific Precision Co')).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole('button', { name: 'Confirm create supplier' }));
    await waitFor(() => {
      expect(screen.getByRole('status')).toHaveTextContent(
        'Created supplier Pacific Precision Co.',
      );
    });
    expect(refetch).toHaveBeenCalledTimes(1);
  });

  it('renders the error card on hook failure', () => {
    useEmbeddedDataMock.mockReturnValue({
      data: undefined,
      isLoading: false,
      error: new Error('x'),
    });
    render(<PurchasingClient />);

    expect(screen.getByText('Failed to load purchasing')).toBeInTheDocument();
  });
});
