// Component test for the Finance > Revenue page client: contracts table,
// status filter, and the expandable per-contract obligations row.

import { fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

const useEmbeddedDataMock = vi.fn();
vi.mock('@/hooks/use-embedded-data', () => ({
  useEmbeddedData: (fetcher: () => Promise<unknown>, options?: unknown) =>
    useEmbeddedDataMock(fetcher, options),
}));

// Enumerate named exports explicitly (Proxy mocks hang vitest imports).
const getRevenueSchedule = vi.fn();
const generateRevenueSchedule = vi.fn();
const recognizeRevenuePeriod = vi.fn();
vi.mock('@/app/actions/finance', () => ({
  getRevenueContracts: vi.fn(),
  getRevenueSchedule: (...args: unknown[]) => getRevenueSchedule(...args),
  generateRevenueSchedule: (...args: unknown[]) => generateRevenueSchedule(...args),
  recognizeRevenuePeriod: (...args: unknown[]) => recognizeRevenuePeriod(...args),
}));

import RevenueClient from '@/components/finance/revenue-client';

afterEach(() => {
  vi.clearAllMocks();
});

const obligation = (overrides: Partial<Record<string, unknown>>) => ({
  id: 'rc_1_ob_1',
  contractId: 'rc_1',
  description: 'Platform subscription',
  allocatedAmount: '9000.00',
  recognitionMethod: 'ratable_over_time',
  recognizedAmount: '4500.00',
  deferredAmount: '4500.00',
  createdAt: '2026-01-01T00:00:00.000Z',
  updatedAt: '2026-01-01T00:00:00.000Z',
  ...overrides,
});

const contract = (overrides: Partial<Record<string, unknown>>) => ({
  id: 'rc_1',
  contractNumber: 'RC-6000',
  customerId: 'cus_100',
  transactionPrice: '12000.00',
  currency: 'USD',
  status: 'active',
  effectiveDate: '2026-01-01',
  obligations: [
    obligation({}),
    obligation({
      id: 'rc_1_ob_2',
      description: 'Onboarding services',
      allocatedAmount: '3000.00',
      recognitionMethod: 'point_in_time',
      recognizedAmount: '0.00',
      deferredAmount: '3000.00',
    }),
  ],
  totalRecognized: '4500.00',
  deferredBalance: '7500.00',
  createdAt: '2026-01-01T00:00:00.000Z',
  updatedAt: '2026-01-01T00:00:00.000Z',
  ...overrides,
});

const data = [
  contract({}),
  contract({
    id: 'rc_2',
    contractNumber: 'RC-6001',
    status: 'completed',
    totalRecognized: '12000.00',
    deferredBalance: '0.00',
    obligations: [],
  }),
];

describe('RevenueClient', () => {
  it('renders contracts with recognized and deferred totals', () => {
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null });
    render(<RevenueClient />);

    expect(screen.getByText('Revenue recognition')).toBeInTheDocument();
    expect(screen.getByText('RC-6000')).toBeInTheDocument();
    expect(screen.getByText('$7,500.00')).toBeInTheDocument();
  });

  it('filters contracts by status', () => {
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null });
    render(<RevenueClient />);

    fireEvent.change(screen.getByLabelText('Filter contracts by status'), {
      target: { value: 'completed' },
    });

    expect(screen.getByText('RC-6001')).toBeInTheDocument();
    expect(screen.queryByText('RC-6000')).not.toBeInTheDocument();
  });

  it('expands a contract row to show its obligations', () => {
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null });
    render(<RevenueClient />);

    expect(screen.queryByText('Platform subscription')).not.toBeInTheDocument();
    fireEvent.click(screen.getByText('RC-6000'));

    expect(screen.getByText('Platform subscription')).toBeInTheDocument();
    expect(screen.getByText('Onboarding services')).toBeInTheDocument();
  });

  it('renders the error card on hook failure', () => {
    useEmbeddedDataMock.mockReturnValue({
      data: undefined,
      isLoading: false,
      error: new Error('x'),
    });
    render(<RevenueClient />);

    expect(screen.getByText('Failed to load revenue contracts')).toBeInTheDocument();
  });

  it('inspects an obligation schedule and runs preview-first period recognition', async () => {
    const refetch = vi.fn().mockResolvedValue(undefined);
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null, refetch });
    getRevenueSchedule.mockResolvedValue({
      obligationId: 'rc_1_ob_1',
      method: 'ratable_over_time',
      entries: [
        { period: 1, periodStart: '2026-01-01', amount: '750.00', status: 'deferred' },
        { period: 2, periodStart: '2026-02-01', amount: '750.00', status: 'deferred' },
      ],
      totalAmount: '1500.00',
      recognizedTotal: '0.00',
      deferredTotal: '1500.00',
    });
    recognizeRevenuePeriod
      .mockResolvedValueOnce({
        preview: true,
        obligationId: 'rc_1_ob_1',
        throughDate: '2026-01-31',
        eligibleCount: 1,
        eligibleAmount: '750.00',
        schedule: null,
      })
      .mockResolvedValueOnce({
        preview: false,
        obligationId: 'rc_1_ob_1',
        throughDate: '2026-01-31',
        eligibleCount: 1,
        eligibleAmount: '750.00',
        actor: 'verified-admin',
        schedule: {
          obligationId: 'rc_1_ob_1',
          method: 'ratable_over_time',
          entries: [
            { period: 1, periodStart: '2026-01-01', amount: '750.00', status: 'recognized' },
            { period: 2, periodStart: '2026-02-01', amount: '750.00', status: 'deferred' },
          ],
          totalAmount: '1500.00',
          recognizedTotal: '750.00',
          deferredTotal: '750.00',
        },
      });

    render(<RevenueClient />);
    fireEvent.click(screen.getByText('RC-6000'));
    fireEvent.click(screen.getAllByRole('button', { name: 'Inspect schedule' })[0]);

    expect(await screen.findByText(/ASC 606 Schedule · Platform subscription/)).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText('Recognize through date'), {
      target: { value: '2026-01-31' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Preview recognition' }));
    expect(await screen.findByText(/1 deferred period\(s\) totaling/i)).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Confirm & recognize' }));
    expect(await screen.findByText(/Recognized 1 period\(s\)/i)).toBeInTheDocument();
    expect(refetch).toHaveBeenCalled();
  });
});
