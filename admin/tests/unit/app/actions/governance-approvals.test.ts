import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('server-only', () => ({}));

const { requireAdminSessionMock, requireFinanceActorMock, getServiceSessionTokenMock } = vi.hoisted(
  () => ({
    requireAdminSessionMock: vi.fn(),
    requireFinanceActorMock: vi.fn(),
    getServiceSessionTokenMock: vi.fn(),
  }),
);

vi.mock('@/lib/shared/auth-session', () => ({
  requireAdminSession: requireAdminSessionMock,
  getServiceSessionToken: getServiceSessionTokenMock,
}));

vi.mock('@/lib/shared/finance-actor', () => ({
  requireFinanceActor: requireFinanceActorMock,
}));

vi.mock('@/lib/stateset-api-url', () => ({
  getServerStateSetApiUrl: () => 'http://127.0.0.1:8080',
}));

import {
  decideGovernanceApproval,
  getGovernanceOutboxHealth,
  listGovernanceApprovals,
  redriveGovernanceOutboxDeadLetter,
} from '@/app/actions/governance';

describe('Governance approval queue & outbox control-plane actions', () => {
  const originalFetch = global.fetch;

  beforeEach(() => {
    vi.clearAllMocks();
    requireAdminSessionMock.mockResolvedValue({ userId: 'op-admin' });
    requireFinanceActorMock.mockResolvedValue('operator:alice');
    getServiceSessionTokenMock.mockReturnValue('svc-token-123');
  });

  afterEach(() => {
    global.fetch = originalFetch;
  });

  it('lists queued approvals and maps snake_case wire fields cleanly', async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(
        JSON.stringify({
          approvals: [
            {
              id: '11111111-1111-4111-8111-111111111111',
              command_type: 'payments.create_refund',
              idempotency_key: 'refund-1',
              requested_by: 'agent:cx',
              tenant_id: 'tenant:acme',
              store_id: 'store:prod',
              scope: 'payments.create_refund',
              reason: 'Damaged shipment',
              amount: { amount: '149.99', currency: 'USD' },
              payload_summary: { order_id: 'ord-1' },
              status: 'pending',
              decided_by: null,
              decision_note: null,
              decided_at: null,
              expires_at: '2027-01-01T00:00:00Z',
              created_at: '2026-12-01T00:00:00Z',
              updated_at: '2026-12-01T00:00:00Z',
            },
          ],
          total: 1,
        }),
        { status: 200, headers: { 'content-type': 'application/json' } },
      ),
    );
    global.fetch = fetchMock as unknown as typeof fetch;

    const rows = await listGovernanceApprovals({ status: 'pending', limit: 25 });
    expect(rows).toHaveLength(1);
    expect(rows[0].commandType).toBe('payments.create_refund');
    expect(rows[0].amount).toEqual({ amount: '149.99', currency: 'USD' });
    expect(fetchMock).toHaveBeenCalledWith(
      'http://127.0.0.1:8080/api/v1/kernel/approvals?status=pending&limit=25',
      expect.objectContaining({
        method: 'GET',
        redirect: 'error',
        headers: expect.objectContaining({ Authorization: 'Bearer svc-token-123' }),
      }),
    );
  });

  it('keeps approval decisions preview-by-default and sends server-derived actor on apply', async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(
        JSON.stringify({
          approval: {
            id: '11111111-1111-4111-8111-111111111111',
            command_type: 'payments.create_refund',
            idempotency_key: 'refund-1',
            requested_by: 'agent:cx',
            scope: 'payments.create_refund',
            status: 'approved',
            decided_by: 'operator:alice',
            decided_at: '2026-12-21T00:00:00Z',
            created_at: '2026-12-20T00:00:00Z',
            updated_at: '2026-12-21T00:00:00Z',
          },
          approval_evidence: {
            approval_id: '11111111-1111-4111-8111-111111111111',
            approved_by: 'operator:alice',
            scope: 'payments.create_refund',
            idempotency_key: 'refund-1',
            approved_at: '2026-12-21T00:00:00Z',
          },
        }),
        { status: 200, headers: { 'content-type': 'application/json' } },
      ),
    );
    global.fetch = fetchMock as unknown as typeof fetch;

    const preview = await decideGovernanceApproval({
      id: '11111111-1111-4111-8111-111111111111',
      decision: 'approve',
      note: 'Checked receipt',
    });
    expect(preview.mode).toBe('preview');
    expect(preview.actor).toBe('operator:alice');
    expect(fetchMock).not.toHaveBeenCalled();

    const applied = await decideGovernanceApproval({
      id: '11111111-1111-4111-8111-111111111111',
      decision: 'approve',
      note: 'Checked receipt',
      apply: true,
    });
    expect(applied.mode).toBe('applied');
    expect(applied.approval?.status).toBe('approved');
    expect(applied.approvalEvidence?.approvedBy).toBe('operator:alice');
    const [, init] = fetchMock.mock.calls[0];
    expect(JSON.parse(String(init?.body))).toEqual({
      decided_by: 'operator:alice',
      note: 'Checked receipt',
    });
  });

  it('fetches outbox health and gates dead-letter redrive with preview-by-default', async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(
        new Response(
          JSON.stringify({
            ready: 3,
            leased: 1,
            delayed: 2,
            dead_lettered: 1,
            published: 42,
            pending_total: 6,
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        ),
      )
      .mockResolvedValueOnce(
        new Response(
          JSON.stringify({
            id: '22222222-2222-4222-8222-222222222222',
            redriven: true,
            reset_attempts: true,
          }),
          { status: 200, headers: { 'content-type': 'application/json' } },
        ),
      );
    global.fetch = fetchMock as unknown as typeof fetch;

    const health = await getGovernanceOutboxHealth();
    expect(health).toEqual({
      ready: 3,
      leased: 1,
      delayed: 2,
      deadLettered: 1,
      published: 42,
      pendingTotal: 6,
    });

    const preview = await redriveGovernanceOutboxDeadLetter({
      id: '22222222-2222-4222-8222-222222222222',
    });
    expect(preview.mode).toBe('preview');
    expect(preview.redriven).toBe(false);
    expect(fetchMock).toHaveBeenCalledTimes(1);

    const applied = await redriveGovernanceOutboxDeadLetter({
      id: '22222222-2222-4222-8222-222222222222',
      apply: true,
    });
    expect(applied.mode).toBe('applied');
    expect(applied.redriven).toBe(true);
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });
});
