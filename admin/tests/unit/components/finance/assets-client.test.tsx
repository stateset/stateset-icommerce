// Component test for the Finance > Assets page client: asset register table,
// status filter, asset registration preview/commit, lifecycle transitions,
// and depreciation schedule generation & posting controls.

import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

const useEmbeddedDataMock = vi.fn();
vi.mock('@/hooks/use-embedded-data', () => ({
  useEmbeddedData: (fetcher: () => Promise<unknown>, options?: unknown) =>
    useEmbeddedDataMock(fetcher, options),
}));

// Enumerate named exports explicitly (Proxy mocks hang vitest imports).
const getAssetDepreciationScheduleMock = vi.fn();
const previewOrCreateFixedAssetMock = vi.fn();
const transitionFixedAssetMock = vi.fn();
const generateFixedAssetScheduleMock = vi.fn();
const postFixedAssetDepreciationMock = vi.fn();
vi.mock('@/app/actions/finance', () => ({
  getFixedAssets: vi.fn(),
  getAssetDepreciationSchedule: (assetId: string) => getAssetDepreciationScheduleMock(assetId),
  previewOrCreateFixedAsset: (input: unknown) => previewOrCreateFixedAssetMock(input),
  transitionFixedAsset: (input: unknown) => transitionFixedAssetMock(input),
  generateFixedAssetSchedule: (assetId: string, options?: unknown) =>
    generateFixedAssetScheduleMock(assetId, options),
  postFixedAssetDepreciation: (assetId: string, periods: number, options?: unknown) =>
    postFixedAssetDepreciationMock(assetId, periods, options),
}));

import AssetsClient from '@/components/finance/assets-client';

afterEach(() => {
  vi.clearAllMocks();
});

const asset = (overrides: Partial<Record<string, unknown>>) => ({
  id: 'fa_5000',
  assetNumber: 'FA-5000',
  name: 'Forklift A',
  category: 'equipment',
  acquisitionDate: '2025-06-01',
  acquisitionCost: '42000.00',
  salvageValue: '2000.00',
  usefulLifeMonths: 120,
  depreciationMethod: 'straight_line',
  status: 'in_service',
  inServiceDate: '2025-06-01',
  accumulatedDepreciation: '14000.00',
  bookValue: '28000.00',
  currency: 'USD',
  createdAt: '2025-06-01T00:00:00.000Z',
  updatedAt: '2025-06-01T00:00:00.000Z',
  ...overrides,
});

const data = [
  asset({}),
  asset({
    id: 'fa_5001',
    assetNumber: 'FA-5001',
    name: 'Packing line',
    status: 'draft',
    accumulatedDepreciation: '0.00',
    bookValue: '96000.00',
    acquisitionCost: '96000.00',
  }),
];

describe('AssetsClient', () => {
  it('renders the asset register with exact-decimal book values', () => {
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null });
    render(<AssetsClient />);

    expect(screen.getByText('Fixed assets')).toBeInTheDocument();
    expect(screen.getByText('FA-5000')).toBeInTheDocument();
    expect(screen.getByText('$28,000.00')).toBeInTheDocument();
  });

  it('filters assets by status', () => {
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null });
    render(<AssetsClient />);

    fireEvent.change(screen.getByLabelText('Filter assets by status'), {
      target: { value: 'draft' },
    });

    expect(screen.getByText('FA-5001')).toBeInTheDocument();
    expect(screen.queryByText('FA-5000')).not.toBeInTheDocument();
  });

  it('expands a row and loads its depreciation schedule', async () => {
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null });
    getAssetDepreciationScheduleMock.mockResolvedValue({
      assetId: 'fa_5000',
      method: 'straight_line',
      entries: [
        {
          period: 1,
          amount: '333.33',
          accumulated: '333.33',
          bookValue: '41666.67',
          status: 'posted',
        },
      ],
      totalDepreciation: '333.33',
    });
    render(<AssetsClient />);

    fireEvent.click(screen.getByText('FA-5000'));

    expect(getAssetDepreciationScheduleMock).toHaveBeenCalledWith('fa_5000');
    await waitFor(() => {
      expect(screen.getByText('$41,666.67')).toBeInTheDocument();
    });
  });

  it('previews and registers a new fixed asset with exact-decimal depreciable base', async () => {
    const refetch = vi.fn().mockResolvedValue(undefined);
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null, refetch });
    previewOrCreateFixedAssetMock
      .mockResolvedValueOnce({
        preview: true,
        name: 'Autonomous pallet jack',
        category: 'equipment',
        acquisitionDate: '2026-07-20',
        acquisitionCost: '25000.50',
        salvageValue: '2500.25',
        depreciableBase: '22500.25',
        usefulLifeMonths: 60,
        depreciationMethod: 'straight_line',
        currency: 'USD',
      })
      .mockResolvedValueOnce({
        preview: false,
        name: 'Autonomous pallet jack',
        category: 'equipment',
        acquisitionDate: '2026-07-20',
        acquisitionCost: '25000.50',
        salvageValue: '2500.25',
        depreciableBase: '22500.25',
        usefulLifeMonths: 60,
        depreciationMethod: 'straight_line',
        currency: 'USD',
        actor: 'verified-admin',
        asset: asset({ id: 'fa_5099', assetNumber: 'FA-5099', name: 'Autonomous pallet jack' }),
      });

    render(<AssetsClient />);

    fireEvent.change(screen.getByLabelText('Asset name'), {
      target: { value: 'Autonomous pallet jack' },
    });
    fireEvent.change(screen.getByLabelText('Acquisition cost'), {
      target: { value: '25000.50' },
    });
    fireEvent.change(screen.getByLabelText('Salvage value'), {
      target: { value: '2500.25' },
    });

    expect(screen.getByTestId('asset-depreciable-base')).toHaveTextContent('$22,500.25');

    fireEvent.click(screen.getByRole('button', { name: 'Preview asset' }));

    await waitFor(() => {
      expect(screen.getByText(/Preview ready — no asset written yet/i)).toBeInTheDocument();
    });
    expect(previewOrCreateFixedAssetMock).toHaveBeenCalledWith(
      expect.objectContaining({
        name: 'Autonomous pallet jack',
        acquisitionCost: '25000.50',
        salvageValue: '2500.25',
        apply: false,
      }),
    );

    fireEvent.click(screen.getByRole('button', { name: 'Confirm & register asset' }));

    await waitFor(() => {
      expect(screen.getByText(/Registered FA-5099/i)).toBeInTheDocument();
    });
    expect(previewOrCreateFixedAssetMock).toHaveBeenLastCalledWith(
      expect.objectContaining({ apply: true }),
    );
    expect(refetch).toHaveBeenCalled();
  });

  it('previews and commits placing a draft asset in service and generating a schedule', async () => {
    const refetch = vi.fn().mockResolvedValue(undefined);
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null, refetch });
    getAssetDepreciationScheduleMock.mockResolvedValue(null);
    transitionFixedAssetMock
      .mockResolvedValueOnce({
        preview: true,
        action: 'place_in_service',
        assetId: 'fa_5001',
        assetNumber: 'FA-5001',
        date: '2026-07-20',
        currency: 'USD',
        bookValue: '96000.00',
      })
      .mockResolvedValueOnce({
        preview: false,
        action: 'place_in_service',
        assetId: 'fa_5001',
        assetNumber: 'FA-5001',
        date: '2026-07-20',
        currency: 'USD',
        bookValue: '96000.00',
        actor: 'verified-admin',
      });
    generateFixedAssetScheduleMock
      .mockResolvedValueOnce({ preview: true, assetId: 'fa_5001' })
      .mockResolvedValueOnce({
        preview: false,
        assetId: 'fa_5001',
        actor: 'verified-admin',
        schedule: {
          assetId: 'fa_5001',
          method: 'straight_line',
          entries: [
            {
              period: 1,
              amount: '937.50',
              accumulated: '937.50',
              bookValue: '95062.50',
              status: 'scheduled',
            },
          ],
          totalDepreciation: '937.50',
        },
      });

    render(<AssetsClient />);
    fireEvent.click(screen.getByText('FA-5001'));

    await waitFor(() => {
      expect(
        screen.getByText('No depreciation schedule generated for this asset.'),
      ).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole('button', { name: 'Preview place in service' }));
    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'Confirm place in service' })).toBeInTheDocument();
    });
    fireEvent.click(screen.getByRole('button', { name: 'Confirm place in service' }));
    await waitFor(() => {
      expect(screen.getByText(/Placed FA-5001 in service/i)).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole('button', { name: 'Preview generate schedule' }));
    await waitFor(() => {
      expect(
        screen.getByRole('button', { name: 'Confirm generate schedule' }),
      ).toBeInTheDocument();
    });
    fireEvent.click(screen.getByRole('button', { name: 'Confirm generate schedule' }));
    await waitFor(() => {
      expect(screen.getByText('$95,062.50')).toBeInTheDocument();
    });
    expect(refetch).toHaveBeenCalledTimes(2);
  });

  it('previews and commits depreciation posting and disposal on an in-service asset', async () => {
    const refetch = vi.fn().mockResolvedValue(undefined);
    useEmbeddedDataMock.mockReturnValue({ data, isLoading: false, error: null, refetch });
    getAssetDepreciationScheduleMock.mockResolvedValue({
      assetId: 'fa_5000',
      method: 'straight_line',
      entries: [
        {
          period: 1,
          amount: '333.33',
          accumulated: '333.33',
          bookValue: '41666.67',
          status: 'scheduled',
        },
      ],
      totalDepreciation: '333.33',
    });
    postFixedAssetDepreciationMock
      .mockResolvedValueOnce({
        preview: true,
        assetId: 'fa_5000',
        requestedPeriods: 1,
        eligibleCount: 1,
        eligibleAmount: '333.33',
        schedule: null,
      })
      .mockResolvedValueOnce({
        preview: false,
        assetId: 'fa_5000',
        requestedPeriods: 1,
        eligibleCount: 1,
        eligibleAmount: '333.33',
        actor: 'verified-admin',
        schedule: {
          assetId: 'fa_5000',
          method: 'straight_line',
          entries: [
            {
              period: 1,
              amount: '333.33',
              accumulated: '333.33',
              bookValue: '41666.67',
              status: 'posted',
            },
          ],
          totalDepreciation: '333.33',
        },
      });
    transitionFixedAssetMock
      .mockResolvedValueOnce({
        preview: true,
        action: 'dispose',
        assetId: 'fa_5000',
        assetNumber: 'FA-5000',
        date: '2026-07-20',
        currency: 'USD',
        bookValue: '28000.00',
        proceeds: '30000.00',
        estimatedGainLoss: '2000.00',
      })
      .mockResolvedValueOnce({
        preview: false,
        action: 'dispose',
        assetId: 'fa_5000',
        assetNumber: 'FA-5000',
        date: '2026-07-20',
        currency: 'USD',
        bookValue: '28000.00',
        proceeds: '30000.00',
        estimatedGainLoss: '2000.00',
        actor: 'verified-admin',
      });

    render(<AssetsClient />);
    fireEvent.click(screen.getByText('FA-5000'));

    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'Preview post depreciation' })).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole('button', { name: 'Preview post depreciation' }));
    await waitFor(() => {
      expect(
        screen.getByRole('button', { name: 'Confirm & post depreciation' }),
      ).toBeInTheDocument();
    });
    fireEvent.click(screen.getByRole('button', { name: 'Confirm & post depreciation' }));
    await waitFor(() => {
      expect(screen.getByText(/Posted 1 depreciation period/i)).toBeInTheDocument();
    });

    fireEvent.change(screen.getByLabelText('Disposal proceeds'), {
      target: { value: '30000.00' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Preview disposal' }));
    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'Confirm disposal' })).toBeInTheDocument();
      expect(screen.getByText('$2,000.00')).toBeInTheDocument();
    });
    fireEvent.click(screen.getByRole('button', { name: 'Confirm disposal' }));
    await waitFor(() => {
      expect(screen.getByText(/Disposed FA-5000/i)).toBeInTheDocument();
    });
    expect(refetch).toHaveBeenCalledTimes(2);
  });

  it('renders the error card on hook failure', () => {
    useEmbeddedDataMock.mockReturnValue({
      data: undefined,
      isLoading: false,
      error: new Error('x'),
    });
    render(<AssetsClient />);

    expect(screen.getByText('Failed to load fixed assets')).toBeInTheDocument();
  });
});
