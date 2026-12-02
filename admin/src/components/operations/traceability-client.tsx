'use client';

import { useMemo, useState } from 'react';
import { Card, CardContent, Badge } from '@stateset/design';
import { useEmbeddedData } from '@/hooks/use-embedded-data';
import {
  getTraceabilityPageData,
  previewOrCreateLot,
  previewOrCreateReceipt,
  previewOrCreateSerial,
  quarantineSerialNumber,
  transitionLot,
  transitionReceipt,
  type CreateLotActionResult,
  type CreateReceiptActionResult,
  type CreateSerialActionResult,
  type QuarantineSerialActionResult,
  type TransitionLotActionResult,
  type TransitionReceiptActionResult,
} from '@/app/actions/operations';
import type { Lot, Receipt, SerialNumber } from '@/lib/embedded';

type DsBadgeVariant =
  | 'default'
  | 'primary'
  | 'accent'
  | 'success'
  | 'warning'
  | 'danger'
  | 'outline';

const lotStatusVariants: Record<string, DsBadgeVariant> = {
  active: 'success',
  quarantine: 'warning',
  quarantined: 'warning',
  expired: 'danger',
  consumed: 'outline',
};

const serialStatusVariants: Record<string, DsBadgeVariant> = {
  available: 'success',
  allocated: 'primary',
  sold: 'accent',
  quarantined: 'warning',
  quarantine: 'warning',
};

const receiptStatusVariants: Record<string, DsBadgeVariant> = {
  expected: 'outline',
  pending: 'outline',
  in_progress: 'primary',
  receiving: 'primary',
  received: 'accent',
  completed: 'success',
  cancelled: 'outline',
};

const NEAR_EXPIRY_DAYS = 30;
const DAY_MS = 24 * 60 * 60 * 1000;

function normalizeStatus(status: string): string {
  return status.trim().toLowerCase().replace(/\s+/g, '_');
}

/** `expired` | `near` | `ok` for a lot's expiration date (display only). */
function expiryState(expirationDate: string | undefined, now: number): 'expired' | 'near' | 'ok' {
  if (!expirationDate) {
    return 'ok';
  }
  const parsed = Date.parse(expirationDate);
  if (Number.isNaN(parsed)) {
    return 'ok';
  }
  if (parsed < now) {
    return 'expired';
  }
  return parsed - now <= NEAR_EXPIRY_DAYS * DAY_MS ? 'near' : 'ok';
}

export default function TraceabilityClient() {
  const { data, isLoading, error, refetch } = useEmbeddedData(() => getTraceabilityPageData(), {
    refreshInterval: 60000,
  });
  const [lotStatusFilter, setLotStatusFilter] = useState('all');
  const [serialStatusFilter, setSerialStatusFilter] = useState('all');

  // Create lot state
  const [lotSku, setLotSku] = useState('');
  const [lotNumberInput, setLotNumberInput] = useState('');
  const [lotQty, setLotQty] = useState('100');
  const [lotExpiry, setLotExpiry] = useState('');
  const [lotCreatePreview, setLotCreatePreview] = useState<CreateLotActionResult | null>(null);

  // Create serial state
  const [serSku, setSerSku] = useState('');
  const [serNumber, setSerNumber] = useState('');
  const [serLotNumber, setSerLotNumber] = useState('');
  const [serCreatePreview, setSerCreatePreview] = useState<CreateSerialActionResult | null>(null);

  // Create receipt state
  const [rcptType, setRcptType] = useState<'purchase_order' | 'return' | 'transfer' | 'adjustment'>(
    'purchase_order',
  );
  const [rcptWarehouseId, setRcptWarehouseId] = useState('1');
  const [rcptCarrier, setRcptCarrier] = useState('');
  const [rcptTracking, setRcptTracking] = useState('');
  const [rcptCreatePreview, setRcptCreatePreview] = useState<CreateReceiptActionResult | null>(
    null,
  );

  // Lifecycle transition previews
  const [lotTransitionPreview, setLotTransitionPreview] =
    useState<TransitionLotActionResult | null>(null);
  const [serialQuarantinePreview, setSerialQuarantinePreview] =
    useState<QuarantineSerialActionResult | null>(null);
  const [receiptTransitionPreview, setReceiptTransitionPreview] =
    useState<TransitionReceiptActionResult | null>(null);
  const [reasonByLot, setReasonByLot] = useState<Record<string, string>>({});
  const [reasonBySerial, setReasonBySerial] = useState<Record<string, string>>({});

  const [busy, setBusy] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const [actionMessage, setActionMessage] = useState<string | null>(null);

  const lotStatuses = useMemo(() => {
    const unique = new Set((data?.lots || []).map((lot) => lot.status));
    return ['all', ...Array.from(unique).sort()];
  }, [data]);

  const serialStatuses = useMemo(() => {
    const unique = new Set((data?.serials || []).map((serial) => serial.status));
    return ['all', ...Array.from(unique).sort()];
  }, [data]);

  const lotNumbers = useMemo(() => {
    const numbers = new Map<string, string>();
    for (const lot of data?.lots || []) {
      numbers.set(lot.id, lot.lotNumber);
    }
    return numbers;
  }, [data]);

  if (isLoading && !data) {
    return (
      <Card>
        <CardContent>
          <div className="animate-pulse space-y-4" data-testid="traceability-loading">
            <div className="h-6 w-48 rounded bg-ds-muted" />
            <div className="h-32 rounded bg-ds-muted" />
          </div>
        </CardContent>
      </Card>
    );
  }

  if (error || !data) {
    return (
      <Card className="border-ds-status-fail/30">
        <CardContent>
          <p className="text-sm text-ds-status-fail">Failed to load traceability data</p>
        </CardContent>
      </Card>
    );
  }

  const now = Date.now();

  const lots: Lot[] =
    lotStatusFilter === 'all'
      ? data.lots
      : data.lots.filter((lot) => lot.status === lotStatusFilter);

  const serials: SerialNumber[] =
    serialStatusFilter === 'all'
      ? data.serials
      : data.serials.filter((serial) => serial.status === serialStatusFilter);

  const receipts: Receipt[] = data.receipts;

  async function handlePreviewCreateLot(event: React.FormEvent) {
    event.preventDefault();
    setBusy(true);
    setActionError(null);
    setActionMessage(null);
    try {
      const result = await previewOrCreateLot({
        sku: lotSku,
        lotNumber: lotNumberInput || undefined,
        quantityProducedExact: lotQty,
        expirationDate: lotExpiry || undefined,
        apply: false,
      });
      setLotCreatePreview(result);
    } catch (err) {
      setLotCreatePreview(null);
      setActionError(err instanceof Error ? err.message : 'Unable to preview lot');
    } finally {
      setBusy(false);
    }
  }

  async function handleCommitCreateLot() {
    if (!lotCreatePreview) return;
    setBusy(true);
    setActionError(null);
    try {
      const result = await previewOrCreateLot({
        sku: lotCreatePreview.sku,
        lotNumber: lotCreatePreview.lotNumber,
        quantityProducedExact: lotCreatePreview.quantityProducedExact,
        expirationDate: lotCreatePreview.expirationDate,
        apply: true,
      });
      setLotCreatePreview(null);
      setLotSku('');
      setLotNumberInput('');
      setLotExpiry('');
      setActionMessage(`Registered lot ${result.lot?.lotNumber ?? ''}.`);
      await refetch?.();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to create lot');
    } finally {
      setBusy(false);
    }
  }

  async function handlePreviewLotTransition(
    lotId: string,
    action: 'quarantine' | 'release_quarantine',
  ) {
    setBusy(true);
    setActionError(null);
    setActionMessage(null);
    try {
      const reason =
        action === 'quarantine' ? reasonByLot[lotId] || 'Quality hold investigation' : undefined;
      const result = await transitionLot({ lotId, action, reason, apply: false });
      setLotTransitionPreview(result);
      setSerialQuarantinePreview(null);
      setReceiptTransitionPreview(null);
    } catch (err) {
      setLotTransitionPreview(null);
      setActionError(err instanceof Error ? err.message : `Unable to preview lot ${action}`);
    } finally {
      setBusy(false);
    }
  }

  async function handleCommitLotTransition() {
    if (!lotTransitionPreview) return;
    setBusy(true);
    setActionError(null);
    try {
      const result = await transitionLot({
        lotId: lotTransitionPreview.lotId,
        action: lotTransitionPreview.action,
        reason: lotTransitionPreview.reason,
        apply: true,
      });
      setLotTransitionPreview(null);
      setActionMessage(`Updated lot ${result.lotNumber} to ${result.targetStatus}.`);
      await refetch?.();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to update lot');
    } finally {
      setBusy(false);
    }
  }

  async function handlePreviewCreateSerial(event: React.FormEvent) {
    event.preventDefault();
    setBusy(true);
    setActionError(null);
    setActionMessage(null);
    try {
      const result = await previewOrCreateSerial({
        sku: serSku,
        serial: serNumber || undefined,
        lotNumber: serLotNumber || undefined,
        apply: false,
      });
      setSerCreatePreview(result);
    } catch (err) {
      setSerCreatePreview(null);
      setActionError(err instanceof Error ? err.message : 'Unable to preview serial');
    } finally {
      setBusy(false);
    }
  }

  async function handleCommitCreateSerial() {
    if (!serCreatePreview) return;
    setBusy(true);
    setActionError(null);
    try {
      const result = await previewOrCreateSerial({
        sku: serCreatePreview.sku,
        serial: serCreatePreview.serial,
        lotNumber: serCreatePreview.lotNumber,
        apply: true,
      });
      setSerCreatePreview(null);
      setSerSku('');
      setSerNumber('');
      setSerLotNumber('');
      setActionMessage(`Registered serial ${result.serialNumber?.serial ?? ''}.`);
      await refetch?.();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to create serial');
    } finally {
      setBusy(false);
    }
  }

  async function handlePreviewSerialQuarantine(serialId: string) {
    setBusy(true);
    setActionError(null);
    setActionMessage(null);
    try {
      const reason = reasonBySerial[serialId] || 'Quality inspection hold';
      const result = await quarantineSerialNumber({ serialId, reason, apply: false });
      setSerialQuarantinePreview(result);
      setLotTransitionPreview(null);
      setReceiptTransitionPreview(null);
    } catch (err) {
      setSerialQuarantinePreview(null);
      setActionError(err instanceof Error ? err.message : 'Unable to preview serial quarantine');
    } finally {
      setBusy(false);
    }
  }

  async function handleCommitSerialQuarantine() {
    if (!serialQuarantinePreview) return;
    setBusy(true);
    setActionError(null);
    try {
      const result = await quarantineSerialNumber({
        serialId: serialQuarantinePreview.serialId,
        reason: serialQuarantinePreview.reason,
        apply: true,
      });
      setSerialQuarantinePreview(null);
      setActionMessage(`Quarantined serial ${result.serial}.`);
      await refetch?.();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to quarantine serial');
    } finally {
      setBusy(false);
    }
  }

  async function handlePreviewCreateReceipt(event: React.FormEvent) {
    event.preventDefault();
    setBusy(true);
    setActionError(null);
    setActionMessage(null);
    try {
      const result = await previewOrCreateReceipt({
        receiptType: rcptType,
        warehouseId: Number.parseInt(rcptWarehouseId, 10),
        carrier: rcptCarrier || undefined,
        trackingNumber: rcptTracking || undefined,
        apply: false,
      });
      setRcptCreatePreview(result);
    } catch (err) {
      setRcptCreatePreview(null);
      setActionError(err instanceof Error ? err.message : 'Unable to preview receipt');
    } finally {
      setBusy(false);
    }
  }

  async function handleCommitCreateReceipt() {
    if (!rcptCreatePreview) return;
    setBusy(true);
    setActionError(null);
    try {
      const result = await previewOrCreateReceipt({
        receiptType: rcptCreatePreview.receiptType as
          | 'purchase_order'
          | 'return'
          | 'transfer'
          | 'adjustment',
        warehouseId: rcptCreatePreview.warehouseId,
        carrier: rcptCreatePreview.carrier,
        trackingNumber: rcptCreatePreview.trackingNumber,
        apply: true,
      });
      setRcptCreatePreview(null);
      setRcptCarrier('');
      setRcptTracking('');
      setActionMessage(`Created receipt ${result.receipt?.receiptNumber ?? ''}.`);
      await refetch?.();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to create receipt');
    } finally {
      setBusy(false);
    }
  }

  async function handlePreviewReceiptTransition(
    receiptId: string,
    action: 'start' | 'complete' | 'cancel',
  ) {
    setBusy(true);
    setActionError(null);
    setActionMessage(null);
    try {
      const result = await transitionReceipt({ receiptId, action, apply: false });
      setReceiptTransitionPreview(result);
      setLotTransitionPreview(null);
      setSerialQuarantinePreview(null);
    } catch (err) {
      setReceiptTransitionPreview(null);
      setActionError(err instanceof Error ? err.message : `Unable to preview receipt ${action}`);
    } finally {
      setBusy(false);
    }
  }

  async function handleCommitReceiptTransition() {
    if (!receiptTransitionPreview) return;
    setBusy(true);
    setActionError(null);
    try {
      const result = await transitionReceipt({
        receiptId: receiptTransitionPreview.receiptId,
        action: receiptTransitionPreview.action,
        apply: true,
      });
      setReceiptTransitionPreview(null);
      setActionMessage(`Updated receipt ${result.receiptNumber} to ${result.targetStatus}.`);
      await refetch?.();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to update receipt');
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold">Traceability</h1>
          <p className="text-sm text-ds-muted-foreground">
            Lot genealogy, serial numbers, and inbound receipts · preview-first operator controls
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-4">
          <label className="flex items-center gap-2 text-sm">
            <span className="text-ds-muted-foreground">Lot status</span>
            <select
              aria-label="Filter lots by status"
              value={lotStatusFilter}
              onChange={(event) => setLotStatusFilter(event.target.value)}
              className="rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
            >
              {lotStatuses.map((status) => (
                <option key={status} value={status}>
                  {status === 'all' ? 'All statuses' : status}
                </option>
              ))}
            </select>
          </label>
          <label className="flex items-center gap-2 text-sm">
            <span className="text-ds-muted-foreground">Serial status</span>
            <select
              aria-label="Filter serials by status"
              value={serialStatusFilter}
              onChange={(event) => setSerialStatusFilter(event.target.value)}
              className="rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
            >
              {serialStatuses.map((status) => (
                <option key={status} value={status}>
                  {status === 'all' ? 'All statuses' : status}
                </option>
              ))}
            </select>
          </label>
        </div>
      </div>

      {actionError && (
        <Card className="border-ds-status-fail/30">
          <CardContent>
            <p className="text-sm text-ds-status-fail" role="alert">
              {actionError}
            </p>
          </CardContent>
        </Card>
      )}

      {actionMessage && (
        <Card className="border-ds-status-pass/30">
          <CardContent>
            <p className="text-sm text-ds-status-pass" role="status">
              {actionMessage}
            </p>
          </CardContent>
        </Card>
      )}

      {lotTransitionPreview && (
        <Card className="border-ds-accent/40">
          <CardContent>
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="space-y-1 text-sm">
                <p className="font-semibold">
                  Preview: {lotTransitionPreview.action} {lotTransitionPreview.lotNumber}
                </p>
                <p className="text-ds-muted-foreground">
                  Status: <span className="font-mono">{lotTransitionPreview.currentStatus}</span> →{' '}
                  <span className="font-mono">{lotTransitionPreview.targetStatus}</span>
                  {lotTransitionPreview.reason ? ` · Reason: ${lotTransitionPreview.reason}` : ''}
                </p>
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={busy}
                  onClick={handleCommitLotTransition}
                  className="rounded-md bg-ds-primary px-3 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                >
                  Confirm {lotTransitionPreview.action}
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => setLotTransitionPreview(null)}
                  className="rounded-md border border-ds-border px-3 py-1.5 text-xs"
                >
                  Dismiss
                </button>
              </div>
            </div>
          </CardContent>
        </Card>
      )}

      {serialQuarantinePreview && (
        <Card className="border-ds-accent/40">
          <CardContent>
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="space-y-1 text-sm">
                <p className="font-semibold">
                  Preview: quarantine {serialQuarantinePreview.serial}
                </p>
                <p className="text-ds-muted-foreground">
                  Status: <span className="font-mono">{serialQuarantinePreview.currentStatus}</span>{' '}
                  → <span className="font-mono">{serialQuarantinePreview.targetStatus}</span> ·
                  Reason: {serialQuarantinePreview.reason}
                </p>
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={busy}
                  onClick={handleCommitSerialQuarantine}
                  className="rounded-md bg-ds-primary px-3 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                >
                  Confirm quarantine
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => setSerialQuarantinePreview(null)}
                  className="rounded-md border border-ds-border px-3 py-1.5 text-xs"
                >
                  Dismiss
                </button>
              </div>
            </div>
          </CardContent>
        </Card>
      )}

      {receiptTransitionPreview && (
        <Card className="border-ds-accent/40">
          <CardContent>
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="space-y-1 text-sm">
                <p className="font-semibold">
                  Preview: {receiptTransitionPreview.action}{' '}
                  {receiptTransitionPreview.receiptNumber}
                </p>
                <p className="text-ds-muted-foreground">
                  Status: <span className="font-mono">{receiptTransitionPreview.currentStatus}</span>{' '}
                  → <span className="font-mono">{receiptTransitionPreview.targetStatus}</span>
                </p>
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={busy}
                  onClick={handleCommitReceiptTransition}
                  className="rounded-md bg-ds-primary px-3 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                >
                  Confirm {receiptTransitionPreview.action}
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => setReceiptTransitionPreview(null)}
                  className="rounded-md border border-ds-border px-3 py-1.5 text-xs"
                >
                  Dismiss
                </button>
              </div>
            </div>
          </CardContent>
        </Card>
      )}

      <div className="grid gap-4 lg:grid-cols-3">
        <Card>
          <CardContent>
            <details>
              <summary className="cursor-pointer text-sm font-semibold">
                Register lot · Preview &amp; commit
              </summary>
              <form onSubmit={handlePreviewCreateLot} className="mt-3 space-y-2.5 text-sm">
                <label className="block space-y-1">
                  <span className="text-xs text-ds-muted-foreground">SKU</span>
                  <input
                    aria-label="New lot SKU"
                    value={lotSku}
                    onChange={(event) => setLotSku(event.target.value)}
                    placeholder="SKU-1000"
                    className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                  />
                </label>
                <div className="grid grid-cols-2 gap-2">
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Lot number (optional)</span>
                    <input
                      aria-label="New lot number"
                      value={lotNumberInput}
                      onChange={(event) => setLotNumberInput(event.target.value)}
                      placeholder="LOT-2026-A"
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                    />
                  </label>
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Quantity produced</span>
                    <input
                      aria-label="New lot quantity"
                      value={lotQty}
                      onChange={(event) => setLotQty(event.target.value)}
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                    />
                  </label>
                </div>
                <label className="block space-y-1">
                  <span className="text-xs text-ds-muted-foreground">
                    Expiration date (optional RFC3339)
                  </span>
                  <input
                    aria-label="New lot expiration"
                    value={lotExpiry}
                    onChange={(event) => setLotExpiry(event.target.value)}
                    placeholder="2027-01-01T00:00:00Z"
                    className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-xs"
                  />
                </label>
                <button
                  type="submit"
                  disabled={busy}
                  className="rounded-md border border-ds-border px-3 py-1.5 text-xs font-medium disabled:opacity-50"
                >
                  Preview lot
                </button>
              </form>
              {lotCreatePreview && (
                <div className="mt-3 space-y-2 rounded-md border border-ds-accent/40 p-3 text-xs">
                  <p className="font-semibold">
                    Lot Preview · {lotCreatePreview.sku} · Qty{' '}
                    {lotCreatePreview.quantityProducedExact}
                  </p>
                  <div className="flex gap-2">
                    <button
                      type="button"
                      disabled={busy}
                      onClick={handleCommitCreateLot}
                      className="rounded-md bg-ds-primary px-3 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                    >
                      Confirm create lot
                    </button>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => setLotCreatePreview(null)}
                      className="rounded-md border border-ds-border px-3 py-1.5 text-xs"
                    >
                      Cancel
                    </button>
                  </div>
                </div>
              )}
            </details>
          </CardContent>
        </Card>

        <Card>
          <CardContent>
            <details>
              <summary className="cursor-pointer text-sm font-semibold">
                Register serial number · Preview &amp; commit
              </summary>
              <form onSubmit={handlePreviewCreateSerial} className="mt-3 space-y-2.5 text-sm">
                <label className="block space-y-1">
                  <span className="text-xs text-ds-muted-foreground">SKU</span>
                  <input
                    aria-label="New serial SKU"
                    value={serSku}
                    onChange={(event) => setSerSku(event.target.value)}
                    placeholder="SKU-1000"
                    className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                  />
                </label>
                <label className="block space-y-1">
                  <span className="text-xs text-ds-muted-foreground">Serial (optional)</span>
                  <input
                    aria-label="New serial value"
                    value={serNumber}
                    onChange={(event) => setSerNumber(event.target.value)}
                    placeholder="SN-00009001"
                    className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                  />
                </label>
                <label className="block space-y-1">
                  <span className="text-xs text-ds-muted-foreground">Lot number (optional)</span>
                  <input
                    aria-label="New serial lot number"
                    value={serLotNumber}
                    onChange={(event) => setSerLotNumber(event.target.value)}
                    placeholder="LOT-2026-A"
                    className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                  />
                </label>
                <button
                  type="submit"
                  disabled={busy}
                  className="rounded-md border border-ds-border px-3 py-1.5 text-xs font-medium disabled:opacity-50"
                >
                  Preview serial
                </button>
              </form>
              {serCreatePreview && (
                <div className="mt-3 space-y-2 rounded-md border border-ds-accent/40 p-3 text-xs">
                  <p className="font-semibold">
                    Serial Preview · {serCreatePreview.sku}
                    {serCreatePreview.serial ? ` · ${serCreatePreview.serial}` : ''}
                  </p>
                  <div className="flex gap-2">
                    <button
                      type="button"
                      disabled={busy}
                      onClick={handleCommitCreateSerial}
                      className="rounded-md bg-ds-primary px-3 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                    >
                      Confirm create serial
                    </button>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => setSerCreatePreview(null)}
                      className="rounded-md border border-ds-border px-3 py-1.5 text-xs"
                    >
                      Cancel
                    </button>
                  </div>
                </div>
              )}
            </details>
          </CardContent>
        </Card>

        <Card>
          <CardContent>
            <details>
              <summary className="cursor-pointer text-sm font-semibold">
                Create inbound receipt · Preview &amp; commit
              </summary>
              <form onSubmit={handlePreviewCreateReceipt} className="mt-3 space-y-2.5 text-sm">
                <div className="grid grid-cols-2 gap-2">
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Receipt type</span>
                    <select
                      aria-label="New receipt type"
                      value={rcptType}
                      onChange={(event) =>
                        setRcptType(
                          event.target.value as
                            | 'purchase_order'
                            | 'return'
                            | 'transfer'
                            | 'adjustment',
                        )
                      }
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                    >
                      <option value="purchase_order">purchase_order</option>
                      <option value="return">return</option>
                      <option value="transfer">transfer</option>
                      <option value="adjustment">adjustment</option>
                    </select>
                  </label>
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Warehouse ID</span>
                    <input
                      aria-label="New receipt warehouse ID"
                      type="number"
                      min={1}
                      value={rcptWarehouseId}
                      onChange={(event) => setRcptWarehouseId(event.target.value)}
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                    />
                  </label>
                </div>
                <div className="grid grid-cols-2 gap-2">
                  <input
                    aria-label="New receipt carrier"
                    value={rcptCarrier}
                    onChange={(event) => setRcptCarrier(event.target.value)}
                    placeholder="Carrier (e.g. UPS)"
                    className="rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-xs"
                  />
                  <input
                    aria-label="New receipt tracking"
                    value={rcptTracking}
                    onChange={(event) => setRcptTracking(event.target.value)}
                    placeholder="Tracking #"
                    className="rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-xs"
                  />
                </div>
                <button
                  type="submit"
                  disabled={busy}
                  className="rounded-md border border-ds-border px-3 py-1.5 text-xs font-medium disabled:opacity-50"
                >
                  Preview receipt
                </button>
              </form>
              {rcptCreatePreview && (
                <div className="mt-3 space-y-2 rounded-md border border-ds-accent/40 p-3 text-xs">
                  <p className="font-semibold">
                    Receipt Preview · {rcptCreatePreview.receiptType} · Warehouse{' '}
                    {rcptCreatePreview.warehouseId}
                  </p>
                  <div className="flex gap-2">
                    <button
                      type="button"
                      disabled={busy}
                      onClick={handleCommitCreateReceipt}
                      className="rounded-md bg-ds-primary px-3 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                    >
                      Confirm create receipt
                    </button>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => setRcptCreatePreview(null)}
                      className="rounded-md border border-ds-border px-3 py-1.5 text-xs"
                    >
                      Cancel
                    </button>
                  </div>
                </div>
              )}
            </details>
          </CardContent>
        </Card>
      </div>

      <Card>
        <CardContent>
          <h2 className="mb-3 text-sm font-semibold uppercase tracking-ds-kicker text-ds-muted-foreground">
            Lots ({lots.length})
          </h2>
          <div className="overflow-x-auto">
            <table className="min-w-full text-sm">
              <thead>
                <tr className="border-b border-ds-border text-left text-ds-muted-foreground">
                  <th className="py-2 pr-4 font-medium">Lot</th>
                  <th className="py-2 pr-4 font-medium">SKU</th>
                  <th className="py-2 pr-4 font-medium">Status</th>
                  <th className="py-2 pr-4 font-medium">Produced on</th>
                  <th className="py-2 pr-4 font-medium">Expires</th>
                  <th className="py-2 pr-4 text-right font-medium">Produced</th>
                  <th className="py-2 pr-4 text-right font-medium">Available</th>
                  <th className="py-2 pr-4 text-right font-medium">Reserved</th>
                  <th className="py-2 text-right font-medium">Actions</th>
                </tr>
              </thead>
              <tbody>
                {lots.map((lot) => {
                  const state = expiryState(lot.expirationDate, now);
                  const status = normalizeStatus(lot.status);
                  const canQuarantine = status === 'active';
                  const canRelease = ['quarantine', 'quarantined'].includes(status);
                  return (
                    <tr key={lot.id} className="border-b border-ds-border/50">
                      <td className="py-2 pr-4 font-mono">{lot.lotNumber}</td>
                      <td className="py-2 pr-4 font-mono">{lot.sku}</td>
                      <td className="py-2 pr-4">
                        <Badge variant={lotStatusVariants[status] || 'default'}>
                          {lot.status}
                        </Badge>
                      </td>
                      <td className="py-2 pr-4">{lot.productionDate || '—'}</td>
                      <td className="py-2 pr-4">
                        <span
                          data-expiry={state}
                          className={
                            state === 'expired'
                              ? 'font-medium text-ds-status-fail'
                              : state === 'near'
                                ? 'font-medium text-ds-status-warn'
                                : undefined
                          }
                        >
                          {lot.expirationDate || '—'}
                          {state === 'near' && ' (soon)'}
                          {state === 'expired' && ' (expired)'}
                        </span>
                      </td>
                      <td className="py-2 pr-4 text-right font-mono">{lot.quantityProduced}</td>
                      <td className="py-2 pr-4 text-right font-mono">{lot.quantityAvailable}</td>
                      <td className="py-2 pr-4 text-right font-mono">{lot.quantityReserved}</td>
                      <td className="py-2 text-right">
                        <div className="inline-flex flex-wrap items-center justify-end gap-1.5">
                          {canQuarantine && (
                            <>
                              <input
                                aria-label={`Quarantine reason for ${lot.lotNumber}`}
                                value={reasonByLot[lot.id] || ''}
                                onChange={(event) =>
                                  setReasonByLot((prev) => ({
                                    ...prev,
                                    [lot.id]: event.target.value,
                                  }))
                                }
                                placeholder="Reason"
                                className="w-24 rounded border border-ds-border bg-ds-background px-1.5 py-0.5 text-xs"
                              />
                              <button
                                type="button"
                                disabled={busy}
                                onClick={() => handlePreviewLotTransition(lot.id, 'quarantine')}
                                className="rounded border border-ds-status-warn/50 px-2 py-0.5 text-xs hover:bg-ds-muted"
                              >
                                Quarantine
                              </button>
                            </>
                          )}
                          {canRelease && (
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() =>
                                handlePreviewLotTransition(lot.id, 'release_quarantine')
                              }
                              className="rounded border border-ds-border px-2 py-0.5 text-xs hover:bg-ds-muted"
                            >
                              Release
                            </button>
                          )}
                        </div>
                      </td>
                    </tr>
                  );
                })}
                {lots.length === 0 && (
                  <tr>
                    <td colSpan={9} className="py-6 text-center text-ds-muted-foreground">
                      No lots match this filter.
                    </td>
                  </tr>
                )}
              </tbody>
            </table>
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardContent>
          <h2 className="mb-3 text-sm font-semibold uppercase tracking-ds-kicker text-ds-muted-foreground">
            Serial numbers ({serials.length})
          </h2>
          <div className="overflow-x-auto">
            <table className="min-w-full text-sm">
              <thead>
                <tr className="border-b border-ds-border text-left text-ds-muted-foreground">
                  <th className="py-2 pr-4 font-medium">Serial</th>
                  <th className="py-2 pr-4 font-medium">SKU</th>
                  <th className="py-2 pr-4 font-medium">Lot</th>
                  <th className="py-2 pr-4 font-medium">Status</th>
                  <th className="py-2 pr-4 font-medium">Owner</th>
                  <th className="py-2 pr-4 font-medium">Location</th>
                  <th className="py-2 text-right font-medium">Actions</th>
                </tr>
              </thead>
              <tbody>
                {serials.map((serial) => {
                  const status = normalizeStatus(serial.status);
                  const canQuarantine = !['quarantine', 'quarantined', 'scrapped'].includes(status);
                  return (
                    <tr key={serial.id} className="border-b border-ds-border/50">
                      <td className="py-2 pr-4 font-mono">{serial.serial}</td>
                      <td className="py-2 pr-4 font-mono">{serial.sku}</td>
                      <td className="py-2 pr-4">
                        {serial.lotId ? lotNumbers.get(serial.lotId) || serial.lotId : '—'}
                      </td>
                      <td className="py-2 pr-4">
                        <Badge variant={serialStatusVariants[status] || 'default'}>
                          {serial.status}
                        </Badge>
                      </td>
                      <td className="py-2 pr-4">{serial.ownerId || '—'}</td>
                      <td className="py-2 pr-4">{serial.locationId ?? '—'}</td>
                      <td className="py-2 text-right">
                        {canQuarantine && (
                          <div className="inline-flex items-center justify-end gap-1.5">
                            <input
                              aria-label={`Quarantine reason for ${serial.serial}`}
                              value={reasonBySerial[serial.id] || ''}
                              onChange={(event) =>
                                setReasonBySerial((prev) => ({
                                  ...prev,
                                  [serial.id]: event.target.value,
                                }))
                              }
                              placeholder="Reason"
                              className="w-24 rounded border border-ds-border bg-ds-background px-1.5 py-0.5 text-xs"
                            />
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handlePreviewSerialQuarantine(serial.id)}
                              className="rounded border border-ds-status-warn/50 px-2 py-0.5 text-xs hover:bg-ds-muted"
                            >
                              Quarantine
                            </button>
                          </div>
                        )}
                      </td>
                    </tr>
                  );
                })}
                {serials.length === 0 && (
                  <tr>
                    <td colSpan={7} className="py-6 text-center text-ds-muted-foreground">
                      No serial numbers match this filter.
                    </td>
                  </tr>
                )}
              </tbody>
            </table>
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardContent>
          <h2 className="mb-3 text-sm font-semibold uppercase tracking-ds-kicker text-ds-muted-foreground">
            Receipts ({receipts.length})
          </h2>
          <div className="overflow-x-auto">
            <table className="min-w-full text-sm">
              <thead>
                <tr className="border-b border-ds-border text-left text-ds-muted-foreground">
                  <th className="py-2 pr-4 font-medium">Receipt</th>
                  <th className="py-2 pr-4 font-medium">Type</th>
                  <th className="py-2 pr-4 font-medium">Warehouse</th>
                  <th className="py-2 pr-4 font-medium">Status</th>
                  <th className="py-2 pr-4 font-medium">Carrier</th>
                  <th className="py-2 pr-4 font-medium">Tracking</th>
                  <th className="py-2 text-right font-medium">Actions</th>
                </tr>
              </thead>
              <tbody>
                {receipts.map((receipt) => {
                  const status = normalizeStatus(receipt.status);
                  const canStart = ['expected', 'pending'].includes(status);
                  const canComplete = ['in_progress', 'receiving', 'received'].includes(status);
                  const canCancel = ['expected', 'pending', 'in_progress', 'receiving'].includes(
                    status,
                  );
                  return (
                    <tr key={receipt.id} className="border-b border-ds-border/50">
                      <td className="py-2 pr-4 font-mono">{receipt.receiptNumber}</td>
                      <td className="py-2 pr-4">{receipt.receiptType}</td>
                      <td className="py-2 pr-4">{receipt.warehouseId}</td>
                      <td className="py-2 pr-4">
                        <Badge variant={receiptStatusVariants[status] || 'default'}>
                          {receipt.status}
                        </Badge>
                      </td>
                      <td className="py-2 pr-4">{receipt.carrier || '—'}</td>
                      <td className="py-2 pr-4 font-mono">{receipt.trackingNumber || '—'}</td>
                      <td className="py-2 text-right">
                        <div className="inline-flex flex-wrap justify-end gap-1.5">
                          {canStart && (
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handlePreviewReceiptTransition(receipt.id, 'start')}
                              className="rounded border border-ds-border px-2 py-0.5 text-xs hover:bg-ds-muted"
                            >
                              Start
                            </button>
                          )}
                          {canComplete && (
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handlePreviewReceiptTransition(receipt.id, 'complete')}
                              className="rounded border border-ds-border px-2 py-0.5 text-xs hover:bg-ds-muted"
                            >
                              Complete
                            </button>
                          )}
                          {canCancel && (
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handlePreviewReceiptTransition(receipt.id, 'cancel')}
                              className="rounded border border-ds-status-fail/40 px-2 py-0.5 text-xs text-ds-status-fail hover:bg-ds-muted"
                            >
                              Cancel
                            </button>
                          )}
                        </div>
                      </td>
                    </tr>
                  );
                })}
                {receipts.length === 0 && (
                  <tr>
                    <td colSpan={7} className="py-6 text-center text-ds-muted-foreground">
                      No receipts found.
                    </td>
                  </tr>
                )}
              </tbody>
            </table>
          </div>
        </CardContent>
      </Card>
    </div>
  );
}
