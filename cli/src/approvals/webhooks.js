/**
 * Approval Webhook Notifier & Signed Human-in-the-Loop Resume Tokens
 *
 * Bridges StateSet's ApprovalQueue with external operator channels (Slack Block Kit,
 * generic HMAC-SHA256 HTTP webhooks, or local Studio UI) so agents hitting an
 * `approval_above` / `requires_approval` boundary can suspend safely, notify a
 * human approver, and resume once signed approval arrives.
 */

import { createHmac, timingSafeEqual } from 'node:crypto';

/**
 * Format an ApprovalRequest into a Slack Block Kit payload.
 *
 * @param {Object} request - ApprovalRequest instance or plain JSON
 * @param {{ approveUrl?: string, rejectUrl?: string }} [links]
 * @returns {Object}
 */
export function buildSlackApprovalPayload(request, links = {}) {
  const blocks = [
    {
      type: 'header',
      text: {
        type: 'plain_text',
        text: `Approval Required: ${request.title || request.domain || 'Commerce Action'}`,
      },
    },
    {
      type: 'section',
      fields: [
        { type: 'mrkdwn', text: `*Request ID:*\n\`${request.id}\`` },
        { type: 'mrkdwn', text: `*Domain:*\n${request.domain || 'general'}` },
        {
          type: 'mrkdwn',
          text: `*Amount:*\n${request.amount !== null && request.amount !== undefined ? String(request.amount) : 'n/a'}`,
        },
        { type: 'mrkdwn', text: `*Requested By:*\n${request.requestedBy || 'agent'}` },
      ],
    },
  ];

  if (request.description) {
    blocks.push({
      type: 'section',
      text: { type: 'mrkdwn', text: `*Details:*\n${request.description}` },
    });
  }

  if (links.approveUrl || links.rejectUrl) {
    const elements = [];
    if (links.approveUrl) {
      elements.push({
        type: 'button',
        style: 'primary',
        text: { type: 'plain_text', text: 'Approve & Resume' },
        url: links.approveUrl,
      });
    }
    if (links.rejectUrl) {
      elements.push({
        type: 'button',
        style: 'danger',
        text: { type: 'plain_text', text: 'Reject' },
        url: links.rejectUrl,
      });
    }
    blocks.push({ type: 'actions', elements });
  }

  return {
    text: `Approval required for ${request.title || request.id}`,
    blocks,
  };
}

/**
 * Compute HMAC-SHA256 signature over a canonical string.
 */
function hmacHex(secret, message) {
  return createHmac('sha256', secret).update(message).digest('hex');
}

/**
 * Constant-time hex equality check.
 */
function safeHexEqual(a, b) {
  if (typeof a !== 'string' || typeof b !== 'string' || a.length !== b.length) return false;
  const bufA = Buffer.from(a, 'utf8');
  const bufB = Buffer.from(b, 'utf8');
  return bufA.length === bufB.length && timingSafeEqual(bufA, bufB);
}

/**
 * Issue a signed, expiring decision token allowing an external approver callback
 * (Slack button, email link, Studio UI) to approve or reject a specific request.
 *
 * @param {{
 *   requestId: string,
 *   decision: 'approve' | 'reject',
 *   approverId: string,
 *   secret: string,
 *   ttlSeconds?: number,
 *   nowMs?: number,
 * }} opts
 * @returns {string}
 */
export function issueDecisionToken({
  requestId,
  decision,
  approverId,
  secret,
  ttlSeconds = 3600,
  nowMs = Date.now(),
}) {
  if (!requestId || !approverId || !secret) {
    throw new Error('requestId, approverId, and secret are required');
  }
  if (!['approve', 'reject'].includes(decision)) {
    throw new Error('decision must be "approve" or "reject"');
  }
  const expiresAt = Math.floor(nowMs / 1000) + ttlSeconds;
  const payload = Buffer.from(
    JSON.stringify({ requestId, decision, approverId, expiresAt }),
    'utf8',
  ).toString('base64url');
  const sig = hmacHex(secret, payload);
  return `${payload}.${sig}`;
}

/**
 * Verify a signed decision token. Fails closed on bad format, signature, or expiry.
 *
 * @param {string} token
 * @param {string} secret
 * @param {number} [nowMs]
 * @returns {{ valid: boolean, payload?: { requestId: string, decision: 'approve'|'reject', approverId: string, expiresAt: number }, error?: string }}
 */
export function verifyDecisionToken(token, secret, nowMs = Date.now()) {
  if (typeof token !== 'string' || !secret) {
    return { valid: false, error: 'missing token or secret' };
  }
  const parts = token.split('.');
  if (parts.length !== 2) {
    return { valid: false, error: 'malformed token' };
  }
  const [payloadB64, sig] = parts;
  const expected = hmacHex(secret, payloadB64);
  if (!safeHexEqual(sig, expected)) {
    return { valid: false, error: 'invalid signature' };
  }
  let payload;
  try {
    payload = JSON.parse(Buffer.from(payloadB64, 'base64url').toString('utf8'));
  } catch {
    return { valid: false, error: 'corrupt token payload' };
  }
  if (
    !payload?.requestId ||
    !payload?.approverId ||
    !['approve', 'reject'].includes(payload.decision)
  ) {
    return { valid: false, error: 'incomplete token payload' };
  }
  if (Math.floor(nowMs / 1000) > Number(payload.expiresAt || 0)) {
    return { valid: false, error: 'token expired' };
  }
  return { valid: true, payload };
}

/**
 * Create a webhook notifier that listens to an ApprovalQueue and delivers
 * Slack or HMAC-signed generic HTTP notifications.
 */
export class ApprovalWebhookNotifier {
  /**
   * @param {{
   *   url: string,
   *   format?: 'slack' | 'generic',
   *   signingSecret?: string,
   *   callbackBaseUrl?: string,
   *   defaultApproverId?: string,
   *   fetchImpl?: Function,
   * }} config
   */
  constructor({
    url,
    format = 'generic',
    signingSecret = null,
    callbackBaseUrl = null,
    defaultApproverId = 'operator:webhook',
    fetchImpl = globalThis.fetch,
  }) {
    if (!url) throw new Error('ApprovalWebhookNotifier requires url');
    this.url = url;
    this.format = format;
    this.signingSecret = signingSecret;
    this.callbackBaseUrl = callbackBaseUrl ? callbackBaseUrl.replace(/\/+$/, '') : null;
    this.defaultApproverId = defaultApproverId;
    this.fetchImpl = fetchImpl;
  }

  /**
   * Attach to an ApprovalQueue EventEmitter.
   * @param {import('./queue.js').ApprovalQueue} queue
   */
  attach(queue) {
    const onCreated = (request) => {
      void this.notify('approval.requested', request).catch(() => {});
    };
    const onEscalated = (request) => {
      void this.notify('approval.escalated', request).catch(() => {});
    };
    queue.on('request:created', onCreated);
    queue.on('request:escalated', onEscalated);
    return () => {
      queue.off('request:created', onCreated);
      queue.off('request:escalated', onEscalated);
    };
  }

  /**
   * Dispatch one webhook notification.
   */
  async notify(eventType, request) {
    const links = {};
    if (this.callbackBaseUrl && this.signingSecret) {
      const approveTok = issueDecisionToken({
        requestId: request.id,
        decision: 'approve',
        approverId: this.defaultApproverId,
        secret: this.signingSecret,
      });
      const rejectTok = issueDecisionToken({
        requestId: request.id,
        decision: 'reject',
        approverId: this.defaultApproverId,
        secret: this.signingSecret,
      });
      links.approveUrl = `${this.callbackBaseUrl}/api/approvals/callback?token=${encodeURIComponent(approveTok)}`;
      links.rejectUrl = `${this.callbackBaseUrl}/api/approvals/callback?token=${encodeURIComponent(rejectTok)}`;
    }

    const bodyObj =
      this.format === 'slack'
        ? buildSlackApprovalPayload(request, links)
        : {
            event: eventType,
            timestamp: new Date().toISOString(),
            request: typeof request.toJSON === 'function' ? request.toJSON() : request,
            links,
          };

    const bodyStr = JSON.stringify(bodyObj);
    const headers = { 'content-type': 'application/json' };
    if (this.signingSecret) {
      const ts = String(Math.floor(Date.now() / 1000));
      headers['x-stateset-timestamp'] = ts;
      headers['x-stateset-signature'] = `sha256=${hmacHex(this.signingSecret, `${ts}.${bodyStr}`)}`;
    }

    const resp = await this.fetchImpl(this.url, {
      method: 'POST',
      headers,
      body: bodyStr,
    });
    return { ok: Boolean(resp?.ok), status: resp?.status ?? 0, body: bodyObj };
  }
}

/**
 * Governed Approval Bridge: suspends a high-value tool/intent into an
 * ApprovalQueue and resumes execution cleanly once approved (including via
 * signed webhook callback token).
 */
export class GovernedApprovalBridge {
  /**
   * @param {{
   *   queue: import('./queue.js').ApprovalQueue,
   *   signingSecret: string,
   *   notifier?: ApprovalWebhookNotifier | null,
   * }} opts
   */
  constructor({ queue, signingSecret, notifier = null }) {
    this.queue = queue;
    this.signingSecret = signingSecret;
    this.notifier = notifier;
    this.pendingActions = new Map();
    this.consumedTokens = new Set();
  }

  /**
   * Suspend an action requiring human approval.
   */
  async suspendAction({
    domain,
    title,
    description,
    amount = null,
    requestedBy = 'agent',
    actionPayload,
    resumeFn = null,
  }) {
    const created = await this.queue.createRequest({
      domain,
      title,
      description,
      amount,
      requestedBy,
      context: { actionPayload },
    });
    const request = created?.request || created;
    if (!request?.id) {
      throw new Error(`No approval chain registered for domain '${domain}'`);
    }
    this.pendingActions.set(request.id, { actionPayload, resumeFn });

    let notification = null;
    if (this.notifier) {
      notification = await this.notifier.notify('approval.requested', request);
    }

    return {
      status: 'pending_approval',
      requestId: request.id,
      request,
      notification,
    };
  }

  /**
   * Apply a signed human approval/rejection token and, if approved and a
   * `resumeFn` was registered, execute and return the resumed outcome.
   */
  async applySignedDecision(token, { reason = '', nowMs = Date.now() } = {}) {
    if (this.consumedTokens.has(token)) {
      return { ok: false, error: 'decision token already used' };
    }
    const verified = verifyDecisionToken(token, this.signingSecret, nowMs);
    if (!verified.valid) {
      return { ok: false, error: verified.error };
    }
    const { requestId, decision, approverId } = verified.payload;
    this.consumedTokens.add(token);

    if (decision === 'reject') {
      const rejected = await this.queue.reject(requestId, approverId, {
        reason: reason || 'Rejected via signed approval callback',
      });
      this.pendingActions.delete(requestId);
      return { ok: true, decision: 'rejected', request: rejected, resumed: false };
    }

    const approved = await this.queue.approve(requestId, approverId, {
      reason: reason || 'Approved via signed approval callback',
    });
    const entry = this.pendingActions.get(requestId);
    let resumeResult = null;
    if (approved.status === 'approved' && entry?.resumeFn) {
      resumeResult = await entry.resumeFn(entry.actionPayload, approved);
      this.pendingActions.delete(requestId);
    }
    return {
      ok: true,
      decision: 'approved',
      request: approved,
      resumed: Boolean(resumeResult !== null),
      result: resumeResult,
    };
  }
}
