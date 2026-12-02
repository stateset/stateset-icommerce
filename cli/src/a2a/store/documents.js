import { createHmac, randomUUID } from 'node:crypto';
import {
  normalizeRequestMoney,
  normalizeQuoteMoney,
  documentFingerprint,
} from '../document-money.js';
import { normalizePaymentMoney, paymentRequestFingerprint } from '../payment-money.js';

export const DOCUMENT_PAYMENT_SCHEMA = `
CREATE TABLE IF NOT EXISTS a2a_document_payment_links (
  payment_id TEXT PRIMARY KEY, document_type TEXT NOT NULL, document_id TEXT NOT NULL,
  fingerprint TEXT NOT NULL, terms TEXT NOT NULL, created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS a2a_document_payments ON a2a_document_payment_links(document_type,document_id);
CREATE TABLE IF NOT EXISTS a2a_document_payment_receipts (
  sequence INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT NOT NULL UNIQUE,
  document_type TEXT NOT NULL, document_id TEXT NOT NULL, payment_id TEXT NOT NULL,
  action TEXT NOT NULL, data TEXT NOT NULL, created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS a2a_document_receipt_payment ON a2a_document_payment_receipts(payment_id,action,sequence);
CREATE TRIGGER IF NOT EXISTS a2a_document_links_no_update BEFORE UPDATE ON a2a_document_payment_links BEGIN SELECT RAISE(ABORT, 'Document payment terms are immutable'); END;
CREATE TRIGGER IF NOT EXISTS a2a_document_links_no_delete BEFORE DELETE ON a2a_document_payment_links BEGIN SELECT RAISE(ABORT, 'Document payment terms are immutable'); END;
CREATE TRIGGER IF NOT EXISTS a2a_document_receipts_no_update BEFORE UPDATE ON a2a_document_payment_receipts BEGIN SELECT RAISE(ABORT, 'Document payment receipts are immutable'); END;
CREATE TRIGGER IF NOT EXISTS a2a_document_receipts_no_delete BEFORE DELETE ON a2a_document_payment_receipts BEGIN SELECT RAISE(ABORT, 'Document payment receipts are immutable'); END;
`;

function recipient(row, type) {
  const metadata = row.metadata ? JSON.parse(row.metadata) : {};
  return type === 'quote'
    ? metadata.seller_payment_address || row.seller_address
    : metadata.requester_payment_address || row.requester_address;
}

/** Methods run inside the payment store's transaction, before any external effect. */
export class A2ADocumentMethods {
  _documentPaymentReceipt(type, id, paymentId, action, data) {
    this.db
      .prepare(
        'INSERT INTO a2a_document_payment_receipts(id,document_type,document_id,payment_id,action,data,created_at) VALUES(?,?,?,?,?,?,?)',
      )
      .run(
        randomUUID(),
        type,
        id,
        paymentId,
        action,
        JSON.stringify(data),
        new Date().toISOString(),
      );
  }

  _documentPayments(type, id) {
    const links = this.db
      .prepare(
        `SELECT * FROM a2a_document_payment_links
      WHERE document_type=? AND document_id=? ORDER BY created_at,payment_id`,
      )
      .all(type, id);
    return links.map((link) => {
      const stored = this.getPayment(link.payment_id);
      if (!stored) throw new Error('Committed document payment is missing');
      const payment = normalizePaymentMoney(stored);
      const attachment = this.db
        .prepare(
          `SELECT * FROM a2a_document_payment_receipts
        WHERE payment_id=? AND action='attach' ORDER BY sequence LIMIT 1`,
        )
        .get(payment.id);
      if (!attachment || attachment.document_type !== type || attachment.document_id !== id)
        throw new Error('Document payment attachment receipt is missing');
      const originalPayment = JSON.parse(attachment.data).payment;
      const terms = JSON.parse(link.terms);
      const current = type === 'quote' ? this.getQuote(id) : this.getPaymentRequest(id);
      if (
        paymentRequestFingerprint(payment) !== payment.request_fingerprint ||
        originalPayment?.id !== payment.id ||
        paymentRequestFingerprint(originalPayment) !== payment.request_fingerprint ||
        payment.reference_type !== type ||
        payment.reference_id !== id ||
        documentFingerprint(type, terms) !== link.fingerprint ||
        documentFingerprint(type, current) !== link.fingerprint
      )
        throw new Error('Document payment commitment mismatch');
      return payment;
    });
  }

  _verifyDocumentPayment(paymentId, { dispatch = false } = {}) {
    const link = this.db
      .prepare('SELECT * FROM a2a_document_payment_links WHERE payment_id=?')
      .get(paymentId);
    if (link) {
      this._documentPayments(link.document_type, link.document_id);
      if (dispatch) {
        const row =
          link.document_type === 'quote'
            ? this.getQuote(link.document_id)
            : this.getPaymentRequest(link.document_id);
        if (
          ['cancelled', 'expired', 'declined'].includes(row.status) ||
          !Number.isFinite(Date.parse(row.expires_at)) ||
          Date.parse(row.expires_at) <= Date.now()
        )
          throw new Error('Payment document expired or cancelled before dispatch');
      }
    } else {
      const payment = this.getPayment(paymentId);
      if (['quote', 'payment_request'].includes(payment?.reference_type))
        throw new Error('Document payment has no durable commitment; reconciliation required');
    }
  }

  _prepareDocumentPayment(payment) {
    const type = payment.reference_type;
    if (!['quote', 'payment_request'].includes(type)) return null;
    if (payment.status && payment.status !== 'pending')
      throw new Error('Document payments must start pending');
    const original =
      type === 'quote'
        ? this.getQuote(payment.reference_id)
        : this.getPaymentRequest(payment.reference_id);
    if (!original) throw new Error('Payment document not found');
    const row = type === 'quote' ? normalizeQuoteMoney(original) : normalizeRequestMoney(original);
    const fingerprint = documentFingerprint(type, row);
    if (payment.reference_fingerprint !== fingerprint)
      throw new Error('Payment document terms changed or were not bound');
    if (!Number.isFinite(Date.parse(row.expires_at)) || Date.parse(row.expires_at) <= Date.now())
      throw new Error('Payment document has expired');
    const payer = type === 'quote' ? row.buyer_address : row.payer_address;
    if (
      (payer && payer !== payment.sender_address) ||
      recipient(row, type) !== payment.recipient_address ||
      row.asset !== payment.asset ||
      row.asset_decimals !== payment.asset_decimals ||
      !row.accepted_networks.includes(payment.network)
    )
      throw new Error('Payment does not match document parties, asset or network');
    const attempts = this._documentPayments(type, row.id);
    const committed = attempts
      .filter((p) => p.status !== 'failed')
      .reduce((sum, p) => sum + BigInt(p.amount), 0n);
    const amount = BigInt(payment.amount);
    if (type === 'quote') {
      if (row.status !== 'quoted' || row.payment_id || attempts.length)
        throw new Error('Quote already has a payment attempt or is not payable');
      if (amount !== BigInt(row.total)) throw new Error('Payment must equal quote total');
    } else {
      if (!['pending', 'processing'].includes(row.status))
        throw new Error('Payment request is not payable');
      const remaining = BigInt(row.amount) - committed;
      if (amount > remaining) throw new Error('Payment exceeds unreserved request amount');
      if (!row.allow_partial && amount !== BigInt(row.amount))
        throw new Error('Partial payments not allowed for this request');
      if (row.minimum_amount && amount < BigInt(row.minimum_amount))
        throw new Error('Payment is below request minimum');
    }
    return { type, row, fingerprint };
  }

  _attachDocumentPayment(payment, binding) {
    if (!binding) return;
    const { type, row, fingerprint } = binding;
    this.db
      .prepare('INSERT INTO a2a_document_payment_links VALUES(?,?,?,?,?,?)')
      .run(payment.id, type, row.id, fingerprint, JSON.stringify(row), new Date().toISOString());
    this._documentPaymentReceipt(type, row.id, payment.id, 'attach', { fingerprint, payment });
    this._reconcileDocumentPayment(payment.id);
  }

  _reconcileDocumentPayment(paymentId) {
    const link = this.db
      .prepare('SELECT * FROM a2a_document_payment_links WHERE payment_id=?')
      .get(paymentId);
    if (!link) return;
    const type = link.document_type;
    const row =
      type === 'quote' ? this.getQuote(link.document_id) : this.getPaymentRequest(link.document_id);
    if (documentFingerprint(type, row) !== link.fingerprint)
      throw new Error('Payment document terms no longer match their commitment');
    const payments = this._documentPayments(type, row.id);
    const confirmed = payments.filter((p) => p.status === 'completed');
    for (const payment of confirmed) {
      const metadata = payment.metadata ? JSON.parse(payment.metadata) : {};
      if (!payment.tx_hash && metadata.simulated !== true)
        throw new Error('Document completion requires settlement evidence');
    }
    const paid = confirmed.reduce((sum, p) => sum + BigInt(p.amount), 0n);
    const now = new Date().toISOString();
    let next;
    if (type === 'quote') {
      if (paid > BigInt(row.total)) throw new Error('Quote payments exceed its total');
      const completed = paid === BigInt(row.total) && paid > 0n;
      const status = completed
        ? row.status === 'fulfilled'
          ? 'fulfilled'
          : 'accepted'
        : payments.every((p) => p.status === 'failed')
          ? 'payment_failed'
          : 'payment_pending';
      next = {
        status,
        payment_id: paymentId,
        accepted_at: completed ? row.accepted_at || now : null,
      };
      this.db
        .prepare(
          'UPDATE a2a_market_quotes SET status=?,payment_id=?,accepted_at=?,updated_at=? WHERE id=?',
        )
        .run(status, paymentId, next.accepted_at, now, row.id);
    } else {
      if (paid > BigInt(row.amount)) throw new Error('Request payments exceed its total');
      const completed = paid === BigInt(row.amount);
      const status = completed
        ? 'paid'
        : ['cancelled', 'expired'].includes(row.status)
          ? row.status
          : payments.some((p) => p.status !== 'failed')
            ? 'processing'
            : 'pending';
      next = {
        status,
        amount_paid: paid.toString(),
        payment_ids: payments.map((p) => p.id),
        paid_at: completed ? row.paid_at || now : null,
      };
      this.db
        .prepare(
          'UPDATE a2a_payment_requests SET status=?,amount_paid=?,payment_ids=?,paid_at=?,updated_at=? WHERE id=?',
        )
        .run(status, next.amount_paid, JSON.stringify(next.payment_ids), next.paid_at, now, row.id);
      if (completed && row.callback_url && row.status !== 'paid') {
        const notificationId = `payment-request:${row.id}:paid`;
        const payload = {
          notification_id: notificationId,
          event: 'payment_request.paid',
          request_id: row.id,
          payment_id: paymentId,
          amount: this.getPayment(paymentId).amount,
          total_paid: paid.toString(),
          asset: row.asset,
          asset_decimals: row.asset_decimals,
        };
        const webhook = this.getWebhookConfig(row.requester_address);
        if (!this.getNotificationLog(notificationId))
          this.createNotificationLog({
            id: notificationId,
            recipient_address: row.requester_address,
            endpoint_url: row.callback_url,
            event_type: 'payment_request.paid',
            payload,
            signature: createHmac('sha256', webhook?.secret || '')
              .update(JSON.stringify(payload))
              .digest('hex'),
          });
      }
    }
    if (Object.keys(next).some((key) => JSON.stringify(row[key]) !== JSON.stringify(next[key]))) {
      this._documentPaymentReceipt(type, row.id, paymentId, 'reconcile', {
        previousStatus: row.status,
        next,
        payments: payments.map((p) => ({
          id: p.id,
          status: p.status,
          amount: p.amount,
          txHash: p.tx_hash,
          intentId: p.intent_id,
        })),
      });
    }
  }
}
