// Component test for the Operations > Fulfillment page client: waves,
// pick tasks, status filters, and preview-first wave/pick controls.

import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

const useEmbeddedDataMock = vi.fn();
vi.mock('@/hooks/use-embedded-data', () => ({
  useEmbeddedData: (fetcher: () => Promise<unknown>, options?: unknown) =>
    useEmbeddedDataMock(fetcher, options),
}));

// Enumerate named exports explicitly (Proxy mocks hang vitest imports).
vi.mock('@/app/actions/operations', () => ({
  getFulfillmentPageData: vi.fn(),
  previewOrCreateWave: vi.fn(),
  transitionFulfillmentWave: vi.fn(),
  transitionPickTask: vi.fn(),
}));

import {
  previewOrCreateWave,
  transitionFulfillmentWave,
  transitionPickTask,
} from '@/app/actions/operations';
import FulfillmentClient from '@/components/operations/fulfillment-client';

afterEach(() => {
  vi.clearAllMocks();
});

const data = {
  waves: [
    {
      id: 'wave_4000',
      waveNumber: 'WAVE-4000',
      warehouseId: 1,
      orderCount: 5,
      status: 'released',
      createdAt: '2026-07-01T00:00:00.000Z',
    },
    {
      id: 'wave_4001',
      waveNumber: 'WAVE-4001',
      warehouseId: 2,
      orderCount: 9,
      status: 'completed',
      createdAt: '2026-07-02T00:00:00.000Z',
    },
  ],
  picks: [
    {
      id: 'pick_5000',
      waveId: 'wave_4000',
      orderId: 'ord_6000',
      sku: 'SKU-1000',
      quantityRequested: 4,
      quantityPicked: 0,
      status: 'pending',
      sourceLocationId: 10,
    },
    {
      id: 'pick_5001',
      waveId: 'wave_4001',
      orderId: 'ord_6001',
      sku: 'SKU-1001',
      quantityRequested: 2,
      quantityPicked: 2,
      status: 'picked',
      sourceLocationId: 11,
      assignedTo: 'picker_1',
    },
  ],
};

describe('FulfillmentClient', () => {
  it('renders waves and pick tasks', () => {
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null });
    render(<FulfillmentClient />);

    expect(screen.getByRole('heading', { level: 1, name: 'Fulfillment' })).toBeInTheDocument();
    expect(screen.getAllByText('WAVE-4000')).toHaveLength(2); // wave row + pick cross-ref
    expect(screen.getByText('pick_5000')).toBeInTheDocument();
    expect(screen.getByText('pick_5001')).toBeInTheDocument();
    expect(screen.getByText('picker_1')).toBeInTheDocument();
  });

  it('filters waves by status', () => {
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null });
    render(<FulfillmentClient />);

    fireEvent.change(screen.getByLabelText('Filter waves by status'), {
      target: { value: 'completed' },
    });

    // Wave table row removed; only the pick-task cross-reference remains.
    expect(screen.getAllByText('WAVE-4001')).toHaveLength(2);
    expect(screen.getAllByText('WAVE-4000')).toHaveLength(1);
  });

  it('filters pick tasks by status', () => {
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null });
    render(<FulfillmentClient />);

    fireEvent.change(screen.getByLabelText('Filter pick tasks by status'), {
      target: { value: 'picked' },
    });

    expect(screen.getByText('pick_5001')).toBeInTheDocument();
    expect(screen.queryByText('pick_5000')).not.toBeInTheDocument();
  });

  it('runs preview-then-confirm flow for creating a fulfillment wave', async () => {
    const refetch = vi.fn().mockResolvedValue(undefined);
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null, refetch });
    vi.mocked(previewOrCreateWave)
      .mockResolvedValueOnce({
        preview: true,
        warehouseId: 1,
        orderIds: ['ord_9001', 'ord_9002'],
        orderCount: 2,
        priority: 1,
      })
      .mockResolvedValueOnce({
        preview: false,
        warehouseId: 1,
        orderIds: ['ord_9001', 'ord_9002'],
        orderCount: 2,
        priority: 1,
        actor: 'admin_ops_1',
        wave: {
          id: 'wave_4099',
          waveNumber: 'WAVE-4099',
          warehouseId: 1,
          orderCount: 2,
          status: 'draft',
          createdAt: '2026-07-20T00:00:00.000Z',
        },
      });

    render(<FulfillmentClient />);
    fireEvent.change(screen.getByLabelText('Wave order IDs'), {
      target: { value: 'ord_9001, ord_9002' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Preview wave' }));

    await waitFor(() => {
      expect(screen.getByText(/Wave Preview · Warehouse 1 · 2 order/)).toBeInTheDocument();
    });
    expect(previewOrCreateWave).toHaveBeenNthCalledWith(1, {
      warehouseId: 1,
      orderIds: ['ord_9001', 'ord_9002'],
      priority: 1,
      notes: undefined,
      apply: false,
    });

    fireEvent.click(screen.getByRole('button', { name: 'Confirm create wave' }));
    await waitFor(() => {
      expect(screen.getByRole('status')).toHaveTextContent('Created WAVE-4099 (2 orders).');
    });
    expect(refetch).toHaveBeenCalledTimes(1);
  });

  it('runs preview-then-confirm flow for completing a wave', async () => {
    const refetch = vi.fn().mockResolvedValue(undefined);
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null, refetch });
    vi.mocked(transitionFulfillmentWave)
      .mockResolvedValueOnce({
        preview: true,
        action: 'complete',
        waveId: 'wave_4000',
        waveNumber: 'WAVE-4000',
        currentStatus: 'released',
        targetStatus: 'completed',
      })
      .mockResolvedValueOnce({
        preview: false,
        action: 'complete',
        waveId: 'wave_4000',
        waveNumber: 'WAVE-4000',
        currentStatus: 'released',
        targetStatus: 'completed',
        actor: 'admin_ops_1',
      });

    render(<FulfillmentClient />);
    fireEvent.click(screen.getByRole('button', { name: 'Complete' }));

    await waitFor(() => {
      expect(screen.getByText(/Preview: complete WAVE-4000/)).toBeInTheDocument();
    });
    fireEvent.click(screen.getByRole('button', { name: 'Confirm complete' }));

    await waitFor(() => {
      expect(screen.getByRole('status')).toHaveTextContent('Updated WAVE-4000 to completed.');
    });
    expect(transitionFulfillmentWave).toHaveBeenNthCalledWith(2, {
      waveId: 'wave_4000',
      action: 'complete',
      apply: true,
    });
    expect(refetch).toHaveBeenCalledTimes(1);
  });

  it('runs preview-then-confirm flow for assigning a pick task', async () => {
    const refetch = vi.fn().mockResolvedValue(undefined);
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null, refetch });
    vi.mocked(transitionPickTask)
      .mockResolvedValueOnce({
        preview: true,
        action: 'assign',
        pickId: 'pick_5000',
        sku: 'SKU-1000',
        currentStatus: 'pending',
        targetStatus: 'assigned',
        assignedTo: 'picker_9',
      })
      .mockResolvedValueOnce({
        preview: false,
        action: 'assign',
        pickId: 'pick_5000',
        sku: 'SKU-1000',
        currentStatus: 'pending',
        targetStatus: 'assigned',
        assignedTo: 'picker_9',
        actor: 'admin_ops_1',
      });

    render(<FulfillmentClient />);
    fireEvent.change(screen.getByLabelText('Assignee for pick_5000'), {
      target: { value: 'picker_9' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Assign' }));

    await waitFor(() => {
      expect(screen.getByText(/Preview: assign pick_5000/)).toBeInTheDocument();
    });
    expect(transitionPickTask).toHaveBeenNthCalledWith(1, {
      pickId: 'pick_5000',
      action: 'assign',
      assignedTo: 'picker_9',
      apply: false,
    });

    fireEvent.click(screen.getByRole('button', { name: 'Confirm assign' }));
    await waitFor(() => {
      expect(screen.getByRole('status')).toHaveTextContent('Updated pick pick_5000 to assigned.');
    });
    expect(transitionPickTask).toHaveBeenNthCalledWith(2, {
      pickId: 'pick_5000',
      action: 'assign',
      assignedTo: 'picker_9',
      apply: true,
    });
    expect(refetch).toHaveBeenCalledTimes(1);
  });

  it('renders the error card on hook failure', () => {
    useEmbeddedDataMock.mockReturnValue({
      data: undefined,
      isLoading: false,
      error: new Error('x'),
    });
    render(<FulfillmentClient />);

    expect(screen.getByText('Failed to load fulfillment data')).toBeInTheDocument();
  });
});
