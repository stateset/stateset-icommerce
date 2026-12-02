// Component test for the Finance > Ledger page client. Drives the
// action-backed loader through its data / error branches.

import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

// Enumerate named exports explicitly (Proxy mocks hang vitest imports).
const getLedgerPageData = vi.fn();
const previewOrCreateJournalEntry = vi.fn();
const postDraftJournalEntry = vi.fn();
const reversePostedJournalEntry = vi.fn();
vi.mock('@/app/actions/finance', () => ({
  getGlPostingConfig: vi.fn().mockResolvedValue(null),
  setGlPostingConfig: vi.fn(),
  getLedgerPageData: (...args: unknown[]) => getLedgerPageData(...args),
  previewOrCreateJournalEntry: (...args: unknown[]) => previewOrCreateJournalEntry(...args),
  postDraftJournalEntry: (...args: unknown[]) => postDraftJournalEntry(...args),
  reversePostedJournalEntry: (...args: unknown[]) => reversePostedJournalEntry(...args),
}));

import LedgerClient from '@/components/finance/ledger-client';

afterEach(() => {
  vi.clearAllMocks();
});

const ledgerData = {
  accounts: [
    {
      id: 'gl_1000',
      accountNumber: '1000',
      name: 'Cash',
      accountType: 'asset',
      balance: 182450.25,
      status: 'active',
    },
  ],
  trialBalance: {
    asOfDate: '2026-07-20',
    totalDebits: 439745.95,
    totalCredits: 439745.95,
    isBalanced: true,
  },
  journalEntries: [
    {
      id: 'je_1',
      entryNumber: 'JE-2000',
      entryDate: '2026-07-18',
      description: 'Daily sales posting',
      status: 'posted',
      createdAt: '2026-07-18T00:00:00.000Z',
    },
  ],
};

describe('LedgerClient', () => {
  it('renders accounts, trial balance, and the balanced badge', async () => {
    getLedgerPageData.mockResolvedValue(ledgerData);
    render(<LedgerClient />);

    expect(await screen.findByText('General Ledger')).toBeInTheDocument();
    expect(screen.getByText('Cash')).toBeInTheDocument();
    expect(screen.getByText('Balanced')).toBeInTheDocument();
    // Exact decimal formatting, twice (debits + credits).
    expect(screen.getAllByText('$439,745.95')).toHaveLength(2);
    expect(screen.getByText('JE-2000')).toBeInTheDocument();
    // Called with an ISO as-of date.
    expect(getLedgerPageData).toHaveBeenCalledWith(expect.stringMatching(/^\d{4}-\d{2}-\d{2}$/));
  });

  it('shows the out-of-balance badge when the engine reports imbalance', async () => {
    getLedgerPageData.mockResolvedValue({
      ...ledgerData,
      trialBalance: { ...ledgerData.trialBalance, isBalanced: false },
    });
    render(<LedgerClient />);

    expect(await screen.findByText('Out of balance')).toBeInTheDocument();
  });

  it('renders the error card when the action fails', async () => {
    getLedgerPageData.mockRejectedValue(new Error('engine down'));
    render(<LedgerClient />);

    await waitFor(() =>
      expect(screen.getByText('Failed to load general ledger')).toBeInTheDocument(),
    );
  });

  it('previews and commits a manual balanced journal entry and reverses a posted entry', async () => {
    getLedgerPageData.mockResolvedValue({
      ...ledgerData,
      accounts: [
        ...ledgerData.accounts,
        {
          id: 'gl_4000',
          accountNumber: '4000',
          name: 'Sales Revenue',
          accountType: 'revenue',
          balance: 182450.25,
          status: 'active',
        },
      ],
    });
    previewOrCreateJournalEntry
      .mockResolvedValueOnce({
        preview: true,
        balanced: true,
        entryDate: '2026-07-20',
        description: 'Manual adjustment',
        lineCount: 2,
        totalDebits: '50.00',
        totalCredits: '50.00',
        autoPost: false,
      })
      .mockResolvedValueOnce({
        preview: false,
        balanced: true,
        entryDate: '2026-07-20',
        description: 'Manual adjustment',
        lineCount: 2,
        totalDebits: '50.00',
        totalCredits: '50.00',
        autoPost: false,
        entry: {
          id: 'je_2',
          entryNumber: 'JE-2001',
          entryDate: '2026-07-20',
          description: 'Manual adjustment',
          status: 'draft',
          createdAt: '2026-07-20T00:00:00.000Z',
        },
      });
    reversePostedJournalEntry
      .mockResolvedValueOnce({
        preview: true,
        action: 'reverse',
        entryId: 'je_1',
        reversalDate: '2026-07-20',
      })
      .mockResolvedValueOnce({
        preview: false,
        action: 'reverse',
        entryId: 'je_1',
        reversalDate: '2026-07-20',
        entry: {
          id: 'je_rev_1',
          entryNumber: 'JE-REV-2000',
          entryDate: '2026-07-20',
          description: 'Reversal',
          status: 'posted',
          createdAt: '2026-07-20T00:00:00.000Z',
        },
      });

    render(<LedgerClient />);
    expect(await screen.findByText('General Ledger')).toBeInTheDocument();

    fireEvent.change(screen.getByLabelText('Journal entry description'), {
      target: { value: 'Manual adjustment' },
    });
    fireEvent.change(screen.getByLabelText('Line 1 debit'), { target: { value: '50.00' } });
    fireEvent.change(screen.getByLabelText('Line 2 credit'), { target: { value: '50.00' } });
    expect(screen.getByText('Entry balanced')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Preview entry' }));
    expect(await screen.findByText(/Preview ready/i)).toBeInTheDocument();
    expect(previewOrCreateJournalEntry).toHaveBeenCalledWith(
      expect.objectContaining({ apply: false, description: 'Manual adjustment' }),
    );

    fireEvent.click(screen.getByRole('button', { name: 'Confirm & commit entry' }));
    expect(await screen.findByText(/Committed JE-2001/i)).toBeInTheDocument();

    // Preview-first reversal flow on posted entry JE-2000
    fireEvent.click(screen.getByRole('button', { name: 'Reverse' }));
    fireEvent.click(screen.getByRole('button', { name: 'Preview action' }));
    expect(await screen.findByRole('button', { name: 'Confirm & commit' })).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Confirm & commit' }));
    expect(await screen.findByText(/Created reversal JE-REV-2000/i)).toBeInTheDocument();
  });
});
