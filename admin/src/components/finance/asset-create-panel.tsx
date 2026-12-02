'use client';

import { useMemo, useState } from 'react';
import { Badge, Card, CardContent } from '@stateset/design';
import {
  previewOrCreateFixedAsset,
  type FixedAssetCreateActionResult,
} from '@/app/actions/finance';
import { addDecimal, isPositiveDecimal, isValidDecimal } from '@/lib/finance/decimal';
import { formatMoney } from '@/lib/finance/format';

const CATEGORIES = [
  'equipment',
  'machinery',
  'vehicle',
  'computer_hardware',
  'software',
  'furniture_and_fixtures',
  'building',
  'leasehold_improvement',
  'land',
  'other',
] as const;

const METHODS = [
  { value: 'straight_line', label: 'Straight line' },
  { value: 'declining_balance', label: 'Declining balance' },
  { value: 'units_of_production', label: 'Units of production' },
] as const;

type AssetCategory = (typeof CATEGORIES)[number];
type AssetMethod = (typeof METHODS)[number]['value'];

interface AssetCreatePanelProps {
  defaultDate: string;
  onCommitted: () => void | Promise<void>;
}

export default function AssetCreatePanel({ defaultDate, onCommitted }: AssetCreatePanelProps) {
  const [name, setName] = useState('');
  const [category, setCategory] = useState<AssetCategory>('equipment');
  const [acquisitionDate, setAcquisitionDate] = useState(defaultDate);
  const [acquisitionCost, setAcquisitionCost] = useState('');
  const [salvageValue, setSalvageValue] = useState('0.00');
  const [usefulLifeMonths, setUsefulLifeMonths] = useState('60');
  const [depreciationMethod, setDepreciationMethod] = useState<AssetMethod>('straight_line');
  const [decliningBalanceRate, setDecliningBalanceRate] = useState('0.20');
  const [inServiceDate, setInServiceDate] = useState('');
  const [currency, setCurrency] = useState('USD');
  const [description, setDescription] = useState('');
  const [preview, setPreview] = useState<FixedAssetCreateActionResult | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [successMessage, setSuccessMessage] = useState<string | null>(null);

  const summary = useMemo(() => {
    const cost = acquisitionCost.trim();
    const salvage = salvageValue.trim() || '0';
    if (!cost || !isValidDecimal(cost) || !isPositiveDecimal(cost)) {
      return { valid: false, depreciableBase: '0.00', reason: 'Enter a positive acquisition cost' };
    }
    if (!isValidDecimal(salvage) || salvage.startsWith('-')) {
      return { valid: false, depreciableBase: '0.00', reason: 'Invalid salvage value' };
    }
    const base = addDecimal(cost, salvage, true);
    if (base.startsWith('-')) {
      return { valid: false, depreciableBase: base, reason: 'Salvage exceeds acquisition cost' };
    }
    const life = Number.parseInt(usefulLifeMonths, 10);
    if (!Number.isInteger(life) || life < 1 || life > 1200) {
      return { valid: false, depreciableBase: base, reason: 'Useful life must be 1–1200 months' };
    }
    if (depreciationMethod === 'declining_balance') {
      const rate = decliningBalanceRate.trim();
      if (
        !rate ||
        !isValidDecimal(rate) ||
        !isPositiveDecimal(rate) ||
        !isPositiveDecimal(addDecimal('1', rate, true))
      ) {
        return {
          valid: false,
          depreciableBase: base,
          reason: 'Declining balance rate must be between 0 and 1',
        };
      }
    }
    return { valid: name.trim().length > 0, depreciableBase: base, reason: null };
  }, [
    acquisitionCost,
    salvageValue,
    usefulLifeMonths,
    depreciationMethod,
    decliningBalanceRate,
    name,
  ]);

  function buildPayload(apply: boolean) {
    return {
      name: name.trim(),
      description: description.trim() || undefined,
      category,
      acquisitionDate,
      acquisitionCost: acquisitionCost.trim(),
      salvageValue: salvageValue.trim() || '0.00',
      usefulLifeMonths: Number.parseInt(usefulLifeMonths, 10),
      depreciationMethod,
      decliningBalanceRate:
        depreciationMethod === 'declining_balance' ? decliningBalanceRate.trim() : undefined,
      inServiceDate: inServiceDate.trim() || undefined,
      currency: currency.trim().toUpperCase() || 'USD',
      apply,
    };
  }

  async function handlePreview(event: React.FormEvent) {
    event.preventDefault();
    setSubmitting(true);
    setError(null);
    setSuccessMessage(null);
    try {
      const result = await previewOrCreateFixedAsset(buildPayload(false));
      setPreview(result);
    } catch (err) {
      setPreview(null);
      setError(err instanceof Error ? err.message : 'Unable to preview fixed asset');
    } finally {
      setSubmitting(false);
    }
  }

  async function handleCommit() {
    setSubmitting(true);
    setError(null);
    try {
      const result = await previewOrCreateFixedAsset(buildPayload(true));
      setPreview(null);
      setName('');
      setDescription('');
      setAcquisitionCost('');
      setSalvageValue('0.00');
      setInServiceDate('');
      setSuccessMessage(
        `Registered ${result.asset?.assetNumber ?? result.name} (${formatMoney(result.acquisitionCost, result.currency)} cost, ${formatMoney(result.depreciableBase, result.currency)} depreciable base).`,
      );
      await onCommitted();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Unable to register fixed asset');
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <Card>
      <CardContent>
        <details>
          <summary className="cursor-pointer text-base font-semibold">
            Register fixed asset · Exact-decimal preview &amp; commit
          </summary>
          <p className="mt-2 text-sm text-ds-muted-foreground">
            Capitalize a new fixed asset using exact decimal strings. Preview validates cost,
            salvage value, and depreciation parameters without writing; committing requires a
            verified finance actor.
          </p>

          <form className="mt-4 space-y-4" onSubmit={handlePreview}>
            <div className="grid gap-4 md:grid-cols-3">
              <label className="block text-sm md:col-span-2">
                Asset name
                <input
                  type="text"
                  required
                  aria-label="Asset name"
                  placeholder="Autonomous pallet jack"
                  value={name}
                  onChange={(event) => {
                    setName(event.target.value);
                    setPreview(null);
                  }}
                  className="mt-1 block w-full rounded border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                />
              </label>
              <label className="block text-sm">
                Category
                <select
                  aria-label="Asset category"
                  value={category}
                  onChange={(event) => {
                    setCategory(event.target.value as AssetCategory);
                    setPreview(null);
                  }}
                  className="mt-1 block w-full rounded border border-ds-border bg-ds-background px-2 py-1.5 text-sm capitalize"
                >
                  {CATEGORIES.map((item) => (
                    <option key={item} value={item}>
                      {item.replaceAll('_', ' ')}
                    </option>
                  ))}
                </select>
              </label>
            </div>

            <div className="grid gap-4 md:grid-cols-4">
              <label className="block text-sm">
                Acquisition date
                <input
                  type="date"
                  required
                  aria-label="Acquisition date"
                  value={acquisitionDate}
                  onChange={(event) => {
                    setAcquisitionDate(event.target.value);
                    setPreview(null);
                  }}
                  className="mt-1 block w-full rounded border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                />
              </label>
              <label className="block text-sm">
                Acquisition cost
                <input
                  type="text"
                  inputMode="decimal"
                  required
                  aria-label="Acquisition cost"
                  placeholder="25000.00"
                  value={acquisitionCost}
                  onChange={(event) => {
                    setAcquisitionCost(event.target.value);
                    setPreview(null);
                  }}
                  className="mt-1 block w-full rounded border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                />
              </label>
              <label className="block text-sm">
                Salvage value
                <input
                  type="text"
                  inputMode="decimal"
                  required
                  aria-label="Salvage value"
                  placeholder="2500.00"
                  value={salvageValue}
                  onChange={(event) => {
                    setSalvageValue(event.target.value);
                    setPreview(null);
                  }}
                  className="mt-1 block w-full rounded border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                />
              </label>
              <label className="block text-sm">
                Useful life (months)
                <input
                  type="number"
                  min={1}
                  max={1200}
                  required
                  aria-label="Useful life months"
                  value={usefulLifeMonths}
                  onChange={(event) => {
                    setUsefulLifeMonths(event.target.value);
                    setPreview(null);
                  }}
                  className="mt-1 block w-full rounded border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                />
              </label>
            </div>

            <div className="grid gap-4 md:grid-cols-4">
              <label className="block text-sm">
                Depreciation method
                <select
                  aria-label="Depreciation method"
                  value={depreciationMethod}
                  onChange={(event) => {
                    setDepreciationMethod(event.target.value as AssetMethod);
                    setPreview(null);
                  }}
                  className="mt-1 block w-full rounded border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                >
                  {METHODS.map((method) => (
                    <option key={method.value} value={method.value}>
                      {method.label}
                    </option>
                  ))}
                </select>
              </label>
              {depreciationMethod === 'declining_balance' && (
                <label className="block text-sm">
                  Declining balance rate
                  <input
                    type="text"
                    inputMode="decimal"
                    required
                    aria-label="Declining balance rate"
                    placeholder="0.20"
                    value={decliningBalanceRate}
                    onChange={(event) => {
                      setDecliningBalanceRate(event.target.value);
                      setPreview(null);
                    }}
                    className="mt-1 block w-full rounded border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                  />
                </label>
              )}
              <label className="block text-sm">
                In-service date (optional)
                <input
                  type="date"
                  aria-label="In-service date"
                  value={inServiceDate}
                  onChange={(event) => {
                    setInServiceDate(event.target.value);
                    setPreview(null);
                  }}
                  className="mt-1 block w-full rounded border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                />
              </label>
              <label className="block text-sm">
                Currency
                <input
                  type="text"
                  maxLength={3}
                  aria-label="Asset currency"
                  value={currency}
                  onChange={(event) => {
                    setCurrency(event.target.value.toUpperCase());
                    setPreview(null);
                  }}
                  className="mt-1 block w-full rounded border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm uppercase"
                />
              </label>
            </div>

            <label className="block text-sm">
              Description (optional)
              <input
                type="text"
                aria-label="Asset description"
                placeholder="Warehouse bay 2 material handling"
                value={description}
                onChange={(event) => {
                  setDescription(event.target.value);
                  setPreview(null);
                }}
                className="mt-1 block w-full rounded border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
              />
            </label>

            <div className="flex flex-wrap items-center justify-between gap-4 rounded-md bg-ds-muted/30 px-3 py-2 text-sm">
              <div className="flex flex-wrap items-center gap-4">
                <span>
                  <span className="text-ds-muted-foreground">Depreciable base </span>
                  <span className="font-mono" data-testid="asset-depreciable-base">
                    {formatMoney(summary.depreciableBase, currency || 'USD')}
                  </span>
                </span>
                {summary.valid ? (
                  <Badge variant="success">Ready for preview</Badge>
                ) : (
                  <Badge variant="warning">{summary.reason ?? 'Complete required fields'}</Badge>
                )}
              </div>
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <button
                type="submit"
                disabled={submitting || !summary.valid}
                className="rounded border border-ds-border bg-ds-background px-4 py-2 text-sm font-medium hover:bg-ds-muted/50 disabled:opacity-50"
              >
                {submitting ? 'Validating…' : 'Preview asset'}
              </button>

              {preview && (
                <button
                  type="button"
                  disabled={submitting}
                  onClick={handleCommit}
                  className="rounded bg-ds-primary px-4 py-2 text-sm font-medium text-ds-primary-foreground disabled:opacity-50"
                >
                  {submitting ? 'Registering…' : 'Confirm & register asset'}
                </button>
              )}
            </div>

            {preview && (
              <div
                role="status"
                className="rounded-md border border-ds-border bg-ds-muted/20 p-3 text-sm"
              >
                <p className="font-medium">Preview ready — no asset written yet</p>
                <p className="mt-1 text-xs text-ds-muted-foreground">
                  {preview.name} ({preview.category.replaceAll('_', ' ')}) · cost{' '}
                  {formatMoney(preview.acquisitionCost, preview.currency)} · salvage{' '}
                  {formatMoney(preview.salvageValue, preview.currency)} · depreciable base{' '}
                  {formatMoney(preview.depreciableBase, preview.currency)} over{' '}
                  {preview.usefulLifeMonths} months ({preview.depreciationMethod.replaceAll('_', ' ')}
                  ).
                </p>
              </div>
            )}

            {error && (
              <p role="alert" className="text-sm text-ds-status-fail">
                {error}
              </p>
            )}

            {successMessage && (
              <p role="status" className="text-sm text-ds-status-pass">
                {successMessage}
              </p>
            )}
          </form>
        </details>
      </CardContent>
    </Card>
  );
}
