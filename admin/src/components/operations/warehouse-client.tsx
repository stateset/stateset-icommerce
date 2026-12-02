'use client';

import { useMemo, useState } from 'react';
import { Card, CardContent, Badge } from '@stateset/design';
import { useEmbeddedData } from '@/hooks/use-embedded-data';
import {
  getWarehousePageData,
  previewOrCreateCycleCount,
  previewOrCreateWarehouse,
  previewOrCreateWarehouseLocation,
  transitionCycleCount,
  type CreateCycleCountActionResult,
  type CreateLocationActionResult,
  type CreateWarehouseActionResult,
  type TransitionCycleCountActionResult,
} from '@/app/actions/operations';
import type { CycleCount, WarehouseLocation } from '@/lib/embedded';

type DsBadgeVariant =
  | 'default'
  | 'primary'
  | 'accent'
  | 'success'
  | 'warning'
  | 'danger'
  | 'outline';

const countStatusVariants: Record<string, DsBadgeVariant> = {
  draft: 'outline',
  in_progress: 'primary',
  completed: 'success',
  cancelled: 'outline',
};

function normalizeStatus(status: string): string {
  return status.trim().toLowerCase().replace(/\s+/g, '_');
}

export default function WarehouseClient() {
  const { data, isLoading, error, refetch } = useEmbeddedData(() => getWarehousePageData(), {
    refreshInterval: 60000,
  });
  const [warehouseFilter, setWarehouseFilter] = useState('all');
  const [countStatusFilter, setCountStatusFilter] = useState('all');

  // Create warehouse state (preview-first)
  const [whCode, setWhCode] = useState('');
  const [whName, setWhName] = useState('');
  const [whType, setWhType] = useState<'distribution' | 'manufacturing' | 'retail' | 'third_party'>(
    'distribution',
  );
  const [whTimezone, setWhTimezone] = useState('America/Los_Angeles');
  const [whPreview, setWhPreview] = useState<CreateWarehouseActionResult | null>(null);

  // Create location state (preview-first)
  const [locWarehouseId, setLocWarehouseId] = useState('1');
  const [locType, setLocType] = useState<
    'pick' | 'bulk' | 'receiving' | 'shipping' | 'staging' | 'quarantine' | 'returns'
  >('pick');
  const [locZone, setLocZone] = useState('');
  const [locAisle, setLocAisle] = useState('');
  const [locRack, setLocRack] = useState('');
  const [locBin, setLocBin] = useState('');
  const [locPreview, setLocPreview] = useState<CreateLocationActionResult | null>(null);

  // Create cycle count state (preview-first)
  const [ccWarehouseId, setCcWarehouseId] = useState('1');
  const [ccSkusText, setCcSkusText] = useState('');
  const [ccPreview, setCcPreview] = useState<CreateCycleCountActionResult | null>(null);

  // Cycle count transition preview
  const [ccTransitionPreview, setCcTransitionPreview] =
    useState<TransitionCycleCountActionResult | null>(null);

  const [busy, setBusy] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const [actionMessage, setActionMessage] = useState<string | null>(null);

  const countStatuses = useMemo(() => {
    const unique = new Set((data?.cycleCounts || []).map((count) => count.status));
    return ['all', ...Array.from(unique).sort()];
  }, [data]);

  const warehouseNames = useMemo(() => {
    const names = new Map<number, string>();
    for (const warehouse of data?.warehouses || []) {
      names.set(warehouse.id, warehouse.name);
    }
    return names;
  }, [data]);

  if (isLoading && !data) {
    return (
      <Card>
        <CardContent>
          <div className="animate-pulse space-y-4" data-testid="warehouse-loading">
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
          <p className="text-sm text-ds-status-fail">Failed to load warehouse data</p>
        </CardContent>
      </Card>
    );
  }

  const locations: WarehouseLocation[] =
    warehouseFilter === 'all'
      ? data.locations
      : data.locations.filter((location) => String(location.warehouseId) === warehouseFilter);

  const cycleCounts: CycleCount[] = (
    countStatusFilter === 'all'
      ? data.cycleCounts
      : data.cycleCounts.filter((count) => count.status === countStatusFilter)
  ).filter((count) => warehouseFilter === 'all' || String(count.warehouseId) === warehouseFilter);

  async function handlePreviewCreateWarehouse(event: React.FormEvent) {
    event.preventDefault();
    setBusy(true);
    setActionError(null);
    setActionMessage(null);
    try {
      const result = await previewOrCreateWarehouse({
        code: whCode,
        name: whName,
        warehouseType: whType,
        timezone: whTimezone || undefined,
        apply: false,
      });
      setWhPreview(result);
    } catch (err) {
      setWhPreview(null);
      setActionError(err instanceof Error ? err.message : 'Unable to preview warehouse');
    } finally {
      setBusy(false);
    }
  }

  async function handleCommitCreateWarehouse() {
    if (!whPreview) return;
    setBusy(true);
    setActionError(null);
    try {
      const result = await previewOrCreateWarehouse({
        code: whPreview.code,
        name: whPreview.name,
        warehouseType: whPreview.warehouseType as
          | 'distribution'
          | 'manufacturing'
          | 'retail'
          | 'third_party',
        timezone: whPreview.timezone,
        apply: true,
      });
      setWhPreview(null);
      setWhCode('');
      setWhName('');
      setActionMessage(`Created warehouse ${result.warehouse?.code ?? result.code}.`);
      await refetch?.();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to create warehouse');
    } finally {
      setBusy(false);
    }
  }

  async function handlePreviewCreateLocation(event: React.FormEvent) {
    event.preventDefault();
    setBusy(true);
    setActionError(null);
    setActionMessage(null);
    try {
      const result = await previewOrCreateWarehouseLocation({
        warehouseId: Number.parseInt(locWarehouseId, 10),
        locationType: locType,
        zone: locZone || undefined,
        aisle: locAisle || undefined,
        rack: locRack || undefined,
        bin: locBin || undefined,
        apply: false,
      });
      setLocPreview(result);
    } catch (err) {
      setLocPreview(null);
      setActionError(err instanceof Error ? err.message : 'Unable to preview location');
    } finally {
      setBusy(false);
    }
  }

  async function handleCommitCreateLocation() {
    if (!locPreview) return;
    setBusy(true);
    setActionError(null);
    try {
      const result = await previewOrCreateWarehouseLocation({
        warehouseId: locPreview.warehouseId,
        locationType: locPreview.locationType as
          | 'pick'
          | 'bulk'
          | 'receiving'
          | 'shipping'
          | 'staging'
          | 'quarantine'
          | 'returns',
        zone: locPreview.zone,
        aisle: locPreview.aisle,
        rack: locPreview.rack,
        bin: locPreview.bin,
        apply: true,
      });
      setLocPreview(null);
      setLocZone('');
      setLocAisle('');
      setLocRack('');
      setLocBin('');
      setActionMessage(`Created location ${result.location?.code ?? 'location'}.`);
      await refetch?.();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to create location');
    } finally {
      setBusy(false);
    }
  }

  async function handlePreviewCreateCycleCount(event: React.FormEvent) {
    event.preventDefault();
    setBusy(true);
    setActionError(null);
    setActionMessage(null);
    try {
      const skus = ccSkusText
        .split(/[\s,]+/)
        .map((v) => v.trim())
        .filter(Boolean);
      const result = await previewOrCreateCycleCount({
        warehouseId: Number.parseInt(ccWarehouseId, 10),
        skus,
        apply: false,
      });
      setCcPreview(result);
    } catch (err) {
      setCcPreview(null);
      setActionError(err instanceof Error ? err.message : 'Unable to preview cycle count');
    } finally {
      setBusy(false);
    }
  }

  async function handleCommitCreateCycleCount() {
    if (!ccPreview) return;
    setBusy(true);
    setActionError(null);
    try {
      const result = await previewOrCreateCycleCount({
        warehouseId: ccPreview.warehouseId,
        skus: ccPreview.skus,
        apply: true,
      });
      setCcPreview(null);
      setCcSkusText('');
      setActionMessage(
        `Scheduled cycle count ${result.cycleCount?.id ?? ''} (${result.lineCount} SKU lines).`,
      );
      await refetch?.();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to create cycle count');
    } finally {
      setBusy(false);
    }
  }

  async function handlePreviewCycleCountTransition(
    cycleCountId: string,
    action: 'start' | 'complete' | 'cancel',
  ) {
    setBusy(true);
    setActionError(null);
    setActionMessage(null);
    try {
      const result = await transitionCycleCount({ cycleCountId, action, apply: false });
      setCcTransitionPreview(result);
    } catch (err) {
      setCcTransitionPreview(null);
      setActionError(
        err instanceof Error ? err.message : `Unable to preview cycle count ${action}`,
      );
    } finally {
      setBusy(false);
    }
  }

  async function handleCommitCycleCountTransition() {
    if (!ccTransitionPreview) return;
    setBusy(true);
    setActionError(null);
    try {
      const result = await transitionCycleCount({
        cycleCountId: ccTransitionPreview.cycleCountId,
        action: ccTransitionPreview.action,
        apply: true,
      });
      setCcTransitionPreview(null);
      setActionMessage(`Updated cycle count ${result.cycleCountId} to ${result.targetStatus}.`);
      await refetch?.();
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Unable to update cycle count');
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold">Warehouse</h1>
          <p className="text-sm text-ds-muted-foreground">
            Warehouses, storage locations, and cycle counts · preview-first operator controls
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-4">
          <label className="flex items-center gap-2 text-sm">
            <span className="text-ds-muted-foreground">Warehouse</span>
            <select
              aria-label="Filter by warehouse"
              value={warehouseFilter}
              onChange={(event) => setWarehouseFilter(event.target.value)}
              className="rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
            >
              <option value="all">All warehouses</option>
              {data.warehouses.map((warehouse) => (
                <option key={warehouse.id} value={String(warehouse.id)}>
                  {warehouse.code}
                </option>
              ))}
            </select>
          </label>
          <label className="flex items-center gap-2 text-sm">
            <span className="text-ds-muted-foreground">Count status</span>
            <select
              aria-label="Filter cycle counts by status"
              value={countStatusFilter}
              onChange={(event) => setCountStatusFilter(event.target.value)}
              className="rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
            >
              {countStatuses.map((status) => (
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

      {ccTransitionPreview && (
        <Card className="border-ds-accent/40">
          <CardContent>
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="space-y-1 text-sm">
                <p className="font-semibold">
                  Preview: {ccTransitionPreview.action} {ccTransitionPreview.cycleCountId}
                </p>
                <p className="text-ds-muted-foreground">
                  Status: <span className="font-mono">{ccTransitionPreview.currentStatus}</span> →{' '}
                  <span className="font-mono">{ccTransitionPreview.targetStatus}</span> ·{' '}
                  {ccTransitionPreview.lineCount} line(s)
                </p>
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={busy}
                  onClick={handleCommitCycleCountTransition}
                  className="rounded-md bg-ds-primary px-3 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                >
                  Confirm {ccTransitionPreview.action}
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => setCcTransitionPreview(null)}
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
                Register warehouse · Preview &amp; commit
              </summary>
              <form onSubmit={handlePreviewCreateWarehouse} className="mt-3 space-y-2.5 text-sm">
                <label className="block space-y-1">
                  <span className="text-xs text-ds-muted-foreground">Warehouse code</span>
                  <input
                    aria-label="New warehouse code"
                    value={whCode}
                    onChange={(event) => setWhCode(event.target.value)}
                    placeholder="WH-WEST"
                    className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                  />
                </label>
                <label className="block space-y-1">
                  <span className="text-xs text-ds-muted-foreground">Warehouse name</span>
                  <input
                    aria-label="New warehouse name"
                    value={whName}
                    onChange={(event) => setWhName(event.target.value)}
                    placeholder="West Coast Hub"
                    className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                  />
                </label>
                <div className="grid grid-cols-2 gap-2">
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Type</span>
                    <select
                      aria-label="New warehouse type"
                      value={whType}
                      onChange={(event) =>
                        setWhType(
                          event.target.value as
                            | 'distribution'
                            | 'manufacturing'
                            | 'retail'
                            | 'third_party',
                        )
                      }
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                    >
                      <option value="distribution">distribution</option>
                      <option value="manufacturing">manufacturing</option>
                      <option value="retail">retail</option>
                      <option value="third_party">third_party</option>
                    </select>
                  </label>
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Timezone</span>
                    <input
                      aria-label="New warehouse timezone"
                      value={whTimezone}
                      onChange={(event) => setWhTimezone(event.target.value)}
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                    />
                  </label>
                </div>
                <button
                  type="submit"
                  disabled={busy}
                  className="rounded-md border border-ds-border px-3 py-1.5 text-xs font-medium disabled:opacity-50"
                >
                  Preview warehouse
                </button>
              </form>
              {whPreview && (
                <div className="mt-3 space-y-2 rounded-md border border-ds-accent/40 p-3 text-xs">
                  <p className="font-semibold">
                    Warehouse Preview · {whPreview.code} ({whPreview.warehouseType})
                  </p>
                  <div className="flex gap-2">
                    <button
                      type="button"
                      disabled={busy}
                      onClick={handleCommitCreateWarehouse}
                      className="rounded-md bg-ds-primary px-3 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                    >
                      Confirm create warehouse
                    </button>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => setWhPreview(null)}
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
                Add storage location · Preview &amp; commit
              </summary>
              <form onSubmit={handlePreviewCreateLocation} className="mt-3 space-y-2.5 text-sm">
                <div className="grid grid-cols-2 gap-2">
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Warehouse ID</span>
                    <input
                      aria-label="Location warehouse ID"
                      type="number"
                      min={1}
                      value={locWarehouseId}
                      onChange={(event) => setLocWarehouseId(event.target.value)}
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                    />
                  </label>
                  <label className="space-y-1">
                    <span className="text-xs text-ds-muted-foreground">Type</span>
                    <select
                      aria-label="New location type"
                      value={locType}
                      onChange={(event) =>
                        setLocType(
                          event.target.value as
                            | 'pick'
                            | 'bulk'
                            | 'receiving'
                            | 'shipping'
                            | 'staging'
                            | 'quarantine'
                            | 'returns',
                        )
                      }
                      className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-sm"
                    >
                      <option value="pick">pick</option>
                      <option value="bulk">bulk</option>
                      <option value="receiving">receiving</option>
                      <option value="shipping">shipping</option>
                      <option value="staging">staging</option>
                      <option value="quarantine">quarantine</option>
                      <option value="returns">returns</option>
                    </select>
                  </label>
                </div>
                <div className="grid grid-cols-4 gap-1.5">
                  <input
                    aria-label="Location zone"
                    value={locZone}
                    onChange={(event) => setLocZone(event.target.value)}
                    placeholder="Zone"
                    className="rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-xs"
                  />
                  <input
                    aria-label="Location aisle"
                    value={locAisle}
                    onChange={(event) => setLocAisle(event.target.value)}
                    placeholder="Aisle"
                    className="rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-xs"
                  />
                  <input
                    aria-label="Location rack"
                    value={locRack}
                    onChange={(event) => setLocRack(event.target.value)}
                    placeholder="Rack"
                    className="rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-xs"
                  />
                  <input
                    aria-label="Location bin"
                    value={locBin}
                    onChange={(event) => setLocBin(event.target.value)}
                    placeholder="Bin"
                    className="rounded-md border border-ds-border bg-ds-background px-2 py-1.5 text-xs"
                  />
                </div>
                <button
                  type="submit"
                  disabled={busy}
                  className="rounded-md border border-ds-border px-3 py-1.5 text-xs font-medium disabled:opacity-50"
                >
                  Preview location
                </button>
              </form>
              {locPreview && (
                <div className="mt-3 space-y-2 rounded-md border border-ds-accent/40 p-3 text-xs">
                  <p className="font-semibold">
                    Location Preview · Warehouse {locPreview.warehouseId} ({locPreview.locationType}
                    )
                  </p>
                  <div className="flex gap-2">
                    <button
                      type="button"
                      disabled={busy}
                      onClick={handleCommitCreateLocation}
                      className="rounded-md bg-ds-primary px-3 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                    >
                      Confirm create location
                    </button>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => setLocPreview(null)}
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
                Schedule cycle count · Preview &amp; commit
              </summary>
              <form onSubmit={handlePreviewCreateCycleCount} className="mt-3 space-y-2.5 text-sm">
                <label className="block space-y-1">
                  <span className="text-xs text-ds-muted-foreground">Warehouse ID</span>
                  <input
                    aria-label="Cycle count warehouse ID"
                    type="number"
                    min={1}
                    value={ccWarehouseId}
                    onChange={(event) => setCcWarehouseId(event.target.value)}
                    className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                  />
                </label>
                <label className="block space-y-1">
                  <span className="text-xs text-ds-muted-foreground">
                    SKUs (comma or newline separated)
                  </span>
                  <input
                    aria-label="Cycle count SKUs"
                    value={ccSkusText}
                    onChange={(event) => setCcSkusText(event.target.value)}
                    placeholder="SKU-1000, SKU-1001"
                    className="w-full rounded-md border border-ds-border bg-ds-background px-2 py-1.5 font-mono text-sm"
                  />
                </label>
                <button
                  type="submit"
                  disabled={busy}
                  className="rounded-md border border-ds-border px-3 py-1.5 text-xs font-medium disabled:opacity-50"
                >
                  Preview cycle count
                </button>
              </form>
              {ccPreview && (
                <div className="mt-3 space-y-2 rounded-md border border-ds-accent/40 p-3 text-xs">
                  <p className="font-semibold">
                    Cycle Count Preview · Warehouse {ccPreview.warehouseId} · {ccPreview.lineCount}{' '}
                    SKU(s)
                  </p>
                  <div className="flex gap-2">
                    <button
                      type="button"
                      disabled={busy}
                      onClick={handleCommitCreateCycleCount}
                      className="rounded-md bg-ds-primary px-3 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                    >
                      Confirm cycle count
                    </button>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => setCcPreview(null)}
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
            Warehouses ({data.warehouses.length})
          </h2>
          <div className="overflow-x-auto">
            <table className="min-w-full text-sm">
              <thead>
                <tr className="border-b border-ds-border text-left text-ds-muted-foreground">
                  <th className="py-2 pr-4 font-medium">Code</th>
                  <th className="py-2 pr-4 font-medium">Name</th>
                  <th className="py-2 pr-4 font-medium">Type</th>
                  <th className="py-2 pr-4 font-medium">Timezone</th>
                  <th className="py-2 font-medium">Active</th>
                </tr>
              </thead>
              <tbody>
                {data.warehouses.map((warehouse) => (
                  <tr key={warehouse.id} className="border-b border-ds-border/50">
                    <td className="py-2 pr-4 font-mono">{warehouse.code}</td>
                    <td className="py-2 pr-4">{warehouse.name}</td>
                    <td className="py-2 pr-4">{warehouse.warehouseType}</td>
                    <td className="py-2 pr-4">{warehouse.timezone || '—'}</td>
                    <td className="py-2">
                      <Badge variant={warehouse.isActive ? 'success' : 'outline'}>
                        {warehouse.isActive ? 'active' : 'inactive'}
                      </Badge>
                    </td>
                  </tr>
                ))}
                {data.warehouses.length === 0 && (
                  <tr>
                    <td colSpan={5} className="py-6 text-center text-ds-muted-foreground">
                      No warehouses found.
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
            Locations ({locations.length})
          </h2>
          <div className="overflow-x-auto">
            <table className="min-w-full text-sm">
              <thead>
                <tr className="border-b border-ds-border text-left text-ds-muted-foreground">
                  <th className="py-2 pr-4 font-medium">Location</th>
                  <th className="py-2 pr-4 font-medium">Warehouse</th>
                  <th className="py-2 pr-4 font-medium">Type</th>
                  <th className="py-2 pr-4 font-medium">Zone</th>
                  <th className="py-2 pr-4 font-medium">Aisle</th>
                  <th className="py-2 pr-4 font-medium">Rack</th>
                  <th className="py-2 pr-4 font-medium">Bin</th>
                  <th className="py-2 font-medium">Flags</th>
                </tr>
              </thead>
              <tbody>
                {locations.map((location) => (
                  <tr key={location.id} className="border-b border-ds-border/50">
                    <td className="py-2 pr-4 font-mono">{location.code}</td>
                    <td className="py-2 pr-4">
                      {warehouseNames.get(location.warehouseId) || location.warehouseId}
                    </td>
                    <td className="py-2 pr-4">{location.locationType}</td>
                    <td className="py-2 pr-4">{location.zone || '—'}</td>
                    <td className="py-2 pr-4">{location.aisle || '—'}</td>
                    <td className="py-2 pr-4">{location.rack || '—'}</td>
                    <td className="py-2 pr-4">{location.bin || '—'}</td>
                    <td className="py-2">
                      <span className="flex gap-1">
                        {location.isPickable && <Badge variant="primary">pickable</Badge>}
                        {location.isReceivable && <Badge variant="accent">receivable</Badge>}
                        {!location.isActive && <Badge variant="outline">inactive</Badge>}
                      </span>
                    </td>
                  </tr>
                ))}
                {locations.length === 0 && (
                  <tr>
                    <td colSpan={8} className="py-6 text-center text-ds-muted-foreground">
                      No locations match this filter.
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
            Cycle counts ({cycleCounts.length})
          </h2>
          <div className="overflow-x-auto">
            <table className="min-w-full text-sm">
              <thead>
                <tr className="border-b border-ds-border text-left text-ds-muted-foreground">
                  <th className="py-2 pr-4 font-medium">Count</th>
                  <th className="py-2 pr-4 font-medium">Warehouse</th>
                  <th className="py-2 pr-4 font-medium">Status</th>
                  <th className="py-2 pr-4 font-medium">Scheduled</th>
                  <th className="py-2 pr-4 font-medium">Counted by</th>
                  <th className="py-2 pr-4 text-right font-medium">Lines</th>
                  <th className="py-2 text-right font-medium">Actions</th>
                </tr>
              </thead>
              <tbody>
                {cycleCounts.map((count) => {
                  const status = normalizeStatus(count.status);
                  const canStart = status === 'draft';
                  const canComplete = status === 'in_progress';
                  const canCancel = status === 'draft' || status === 'in_progress';
                  return (
                    <tr key={count.id} className="border-b border-ds-border/50">
                      <td className="py-2 pr-4 font-mono">{count.id}</td>
                      <td className="py-2 pr-4">
                        {warehouseNames.get(count.warehouseId) || count.warehouseId}
                      </td>
                      <td className="py-2 pr-4">
                        <Badge variant={countStatusVariants[status] || 'default'}>
                          {count.status}
                        </Badge>
                      </td>
                      <td className="py-2 pr-4">{count.scheduledDate || '—'}</td>
                      <td className="py-2 pr-4">{count.countedBy || '—'}</td>
                      <td className="py-2 pr-4 text-right font-mono">{count.lines.length}</td>
                      <td className="py-2 text-right">
                        <div className="inline-flex flex-wrap justify-end gap-1.5">
                          {canStart && (
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handlePreviewCycleCountTransition(count.id, 'start')}
                              className="rounded border border-ds-border px-2 py-0.5 text-xs hover:bg-ds-muted"
                            >
                              Start
                            </button>
                          )}
                          {canComplete && (
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() =>
                                handlePreviewCycleCountTransition(count.id, 'complete')
                              }
                              className="rounded border border-ds-border px-2 py-0.5 text-xs hover:bg-ds-muted"
                            >
                              Complete
                            </button>
                          )}
                          {canCancel && (
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handlePreviewCycleCountTransition(count.id, 'cancel')}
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
                {cycleCounts.length === 0 && (
                  <tr>
                    <td colSpan={7} className="py-6 text-center text-ds-muted-foreground">
                      No cycle counts match this filter.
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
