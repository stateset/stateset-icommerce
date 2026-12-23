/**
 * Tests for the active-org server actions auth guard
 *
 * Server actions bypass the API middleware, so `setActiveOrg` and
 * `clearActiveOrg` in `@/app/actions/active-org` must enforce the admin
 * session themselves via `requireAdminSession()`. These tests lock down
 * that contract, plus the org-id validation behind the guard.
 *
 * @module tests/unit/app/actions/active-org
 */

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { ADMIN_SESSION_COOKIE } from '@/lib/shared/auth-session';
import { ACTIVE_ORG_COOKIE, isValidOrgId } from '@/lib/shared/active-org';
import { ORG_ID_MAX_LENGTH, orgIdSchema } from '@/lib/shared/schemas';

// Mock next/headers cookies() — must be before imports. `setActiveOrg`
// uses the object form `set({ name, value, ... })`, so the mock accepts
// both the object and (name, value) signatures.
const cookieStore = vi.hoisted(() => new Map<string, { value: string }>());
vi.mock('next/headers', () => ({
  cookies: vi.fn(() =>
    Promise.resolve({
      get: (name: string) => cookieStore.get(name),
      set: (
        nameOrSpec: string | { name: string; value: string },
        value?: string
      ) => {
        if (typeof nameOrSpec === 'string') {
          cookieStore.set(nameOrSpec, { value: value ?? '' });
        } else {
          cookieStore.set(nameOrSpec.name, { value: nameOrSpec.value });
        }
      },
      delete: (name: string) => {
        cookieStore.delete(name);
      },
    })
  ),
}));

import { setActiveOrg, clearActiveOrg } from '@/app/actions/active-org';

beforeEach(() => {
  cookieStore.clear();
  vi.clearAllMocks();
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
});

const UNAUTHORIZED = { statusCode: 401, code: 'UNAUTHORIZED' };
const VALIDATION_ERROR = {
  name: 'ValidationError',
  statusCode: 422,
  code: 'VALIDATION_ERROR',
};

describe('active-org actions auth guard', () => {
  describe('without a session', () => {
    it('rejects setActiveOrg and never writes the cookie', async () => {
      await expect(setActiveOrg('acme')).rejects.toMatchObject(UNAUTHORIZED);
      expect(cookieStore.has(ACTIVE_ORG_COOKIE)).toBe(false);
    });

    it('rejects clearActiveOrg and leaves the cookie intact', async () => {
      cookieStore.set(ACTIVE_ORG_COOKIE, { value: 'acme' });

      await expect(clearActiveOrg()).rejects.toMatchObject(UNAUTHORIZED);
      expect(cookieStore.get(ACTIVE_ORG_COOKIE)).toEqual({ value: 'acme' });
    });

    it('rejects before validating the orgId (auth comes first)', async () => {
      await expect(setActiveOrg('not valid!')).rejects.toMatchObject(UNAUTHORIZED);
    });

    it('ignores a whitespace-only session cookie', async () => {
      cookieStore.set(ADMIN_SESSION_COOKIE, { value: '   ' });

      await expect(setActiveOrg('acme')).rejects.toMatchObject(UNAUTHORIZED);
      expect(cookieStore.has(ACTIVE_ORG_COOKIE)).toBe(false);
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

    it('allows setActiveOrg to write the cookie', async () => {
      await setActiveOrg('acme');
      expect(cookieStore.get(ACTIVE_ORG_COOKIE)).toEqual({ value: 'acme' });
    });

    it('still rejects an invalid orgId', async () => {
      await expect(setActiveOrg('not valid!')).rejects.toThrow(/Invalid orgId/);
      expect(cookieStore.has(ACTIVE_ORG_COOKIE)).toBe(false);
    });

    it('allows clearActiveOrg to delete the cookie', async () => {
      cookieStore.set(ACTIVE_ORG_COOKIE, { value: 'acme' });

      await clearActiveOrg();
      expect(cookieStore.has(ACTIVE_ORG_COOKIE)).toBe(false);
    });
  });

  describe('when admin auth is disabled (dev mode)', () => {
    it('skips the session requirement, mirroring the middleware bypass', async () => {
      vi.stubEnv('STATESET_ADMIN_DISABLE_AUTH', 'true');

      await setActiveOrg('globex');
      expect(cookieStore.get(ACTIVE_ORG_COOKIE)).toEqual({ value: 'globex' });

      await clearActiveOrg();
      expect(cookieStore.has(ACTIVE_ORG_COOKIE)).toBe(false);
    });

    it('still requires a session in production even with the flag set', async () => {
      vi.stubEnv('NODE_ENV', 'production');
      vi.stubEnv('STATESET_ADMIN_DISABLE_AUTH', 'true');

      await expect(setActiveOrg('acme')).rejects.toMatchObject(UNAUTHORIZED);
      await expect(clearActiveOrg()).rejects.toMatchObject(UNAUTHORIZED);
      expect(cookieStore.has(ACTIVE_ORG_COOKIE)).toBe(false);
    });
  });
});

// ===========================================================================
// Input validation
// ===========================================================================

describe('setActiveOrg input validation', () => {
  beforeEach(() => {
    cookieStore.clear();
    cookieStore.set(ADMIN_SESSION_COOKIE, { value: 'test-session-token' });
    vi.stubGlobal(
      'fetch',
      vi.fn().mockResolvedValue({
        ok: true,
        json: async () => ({ authenticated: true, user: { id: 'admin-1', role: 'admin' } }),
      }),
    );
  });

  it('raises a typed ValidationError, not a bare Error', async () => {
    await expect(setActiveOrg('not valid!')).rejects.toMatchObject(VALIDATION_ERROR);
    expect(cookieStore.has(ACTIVE_ORG_COOKIE)).toBe(false);
  });

  it('names the offending field and keeps the operator-facing message', async () => {
    await expect(setActiveOrg('a/b')).rejects.toMatchObject({
      details: [{ field: 'orgId' }],
    });
    await expect(setActiveOrg('a/b')).rejects.toThrow(/Invalid orgId/);
  });

  it('rejects an over-long id', async () => {
    await expect(setActiveOrg('a'.repeat(ORG_ID_MAX_LENGTH + 1))).rejects.toMatchObject(
      VALIDATION_ERROR
    );
    expect(cookieStore.has(ACTIVE_ORG_COOKIE)).toBe(false);
  });

  it('still accepts every id the switcher can offer', async () => {
    await setActiveOrg('a'.repeat(ORG_ID_MAX_LENGTH));
    expect(cookieStore.get(ACTIVE_ORG_COOKIE)?.value).toBe('a'.repeat(ORG_ID_MAX_LENGTH));
  });

  // `orgIdSchema` restates the rule that `isValidOrgId` enforces for the
  // cookie reader. Two copies of one rule drift, so pin them together.
  it('agrees with isValidOrgId on every shape either side has ever cared about', () => {
    const cases: unknown[] = [
      'acme',
      'ACME-001',
      'org_42.test',
      'a',
      'a'.repeat(ORG_ID_MAX_LENGTH),
      'a'.repeat(ORG_ID_MAX_LENGTH + 1),
      '',
      '   ',
      'has space',
      'has/slash',
      'has;semi',
      'has<>tag',
      'has=equals',
      'has\nnewline',
      'a"; evil; b="c',
      null,
      undefined,
      42,
      {},
    ];
    for (const value of cases) {
      expect(orgIdSchema.safeParse(value).success, `orgIdSchema on ${JSON.stringify(value)}`).toBe(
        isValidOrgId(value)
      );
    }
  });
});
