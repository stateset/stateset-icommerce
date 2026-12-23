/**
 * Human-in-the-loop escalation notifier for Kernel Approval Queue requests.
 *
 * Delivers signed, SSRF-safe approval notifications to Slack, Microsoft Teams,
 * or generic operator webhooks so human approvers can approve/deny high-value
 * agent actions out of band. Never leaks secrets or accepts webhook URLs from
 * untrusted model arguments.
 */
import { createHmac } from 'node:crypto';
import { validateFetchUrl } from '../utils/url-validator.js';

const DEFAULT_TIMEOUT_MS = 10_000;

function assertHttpsWebhookUrl(rawUrl, allowLocalhost = false) {
  let parsed;
  try {
    parsed = new URL(rawUrl);
  } catch {
    throw new Error('Invalid approval webhook URL: malformed URL');
  }
  if (!allowLocalhost) {
    try {
      validateFetchUrl(rawUrl);
    } catch (err) {
      throw new Error(`Invalid approval webhook URL: ${err.message}`);
    }
    if (parsed.protocol !== 'https:') {
      throw new Error('Approval escalation webhooks must use HTTPS');
    }
  }
  return parsed.toString();
}

export function buildSlackApprovalPayload(approval, { adminBaseUrl = null } = {}) {
  const reviewUrl = adminBaseUrl
    ? `${adminBaseUrl.replace(/\/$/, '')}/governance?approval=${encodeURIComponent(approval.id)}`
    : null;
  const amountLine = approval.amount
    ? `*Amount:* ${approval.amount} ${approval.currency || ''}`.trim()
    : '*Amount:* N/A';

  return {
    text: `Approval required: ${approval.commandType} (${approval.id})`,
    blocks: [
      {
        type: 'header',
        text: { type: 'plain_text', text: `StateSet Approval Required: ${approval.commandType}` },
      },
      {
        type: 'section',
        fields: [
          { type: 'mrkdwn', text: `*Approval ID:*\n\`${approval.id}\`` },
          { type: 'mrkdwn', text: `*Requested By:*\n\`${approval.requestedBy}\`` },
          { type: 'mrkdwn', text: `*Scope:*\n\`${approval.scope}\`` },
          { type: 'mrkdwn', text: amountLine },
        ],
      },
      {
        type: 'context',
        elements: [
          {
            type: 'mrkdwn',
            text: `Tenant: \`${approval.tenantId}\` | Store: \`${approval.storeId}\` | Expires: ${approval.expiresAt}${reviewUrl ? ` | <${reviewUrl}|Review in Admin>` : ''}`,
          },
        ],
      },
    ],
  };
}

export function buildTeamsApprovalPayload(approval, { adminBaseUrl = null } = {}) {
  const reviewUrl = adminBaseUrl
    ? `${adminBaseUrl.replace(/\/$/, '')}/governance?approval=${encodeURIComponent(approval.id)}`
    : null;
  return {
    '@type': 'MessageCard',
    '@context': 'https://schema.org/extensions',
    summary: `StateSet Approval Required: ${approval.commandType}`,
    themeColor: 'D97706',
    title: `StateSet Approval Required — ${approval.commandType}`,
    sections: [
      {
        facts: [
          { name: 'Approval ID', value: approval.id },
          { name: 'Requested By', value: approval.requestedBy },
          { name: 'Scope', value: approval.scope },
          { name: 'Tenant / Store', value: `${approval.tenantId} / ${approval.storeId}` },
          ...(approval.amount
            ? [{ name: 'Amount', value: `${approval.amount} ${approval.currency || ''}`.trim() }]
            : []),
          { name: 'Expires At', value: approval.expiresAt },
        ],
      },
    ],
    ...(reviewUrl
      ? {
          potentialAction: [
            {
              '@type': 'OpenUri',
              name: 'Review in StateSet Admin',
              targets: [{ os: 'default', uri: reviewUrl }],
            },
          ],
        }
      : {}),
  };
}

/**
 * Dispatch an approval escalation notification to Slack, Teams, or a signed webhook.
 */
export async function sendApprovalEscalation({
  channel = 'webhook',
  webhookUrl,
  signingSecret = null,
  approval,
  adminBaseUrl = null,
  allowLocalhost = false,
  timeoutMs = DEFAULT_TIMEOUT_MS,
  fetchImpl = globalThis.fetch,
}) {
  if (!approval?.id || !approval?.requestedBy || !approval?.commandType) {
    throw new Error('Approval object requires id, requestedBy, and commandType');
  }
  const url = assertHttpsWebhookUrl(webhookUrl, allowLocalhost);

  let payload;
  if (channel === 'slack') {
    payload = buildSlackApprovalPayload(approval, { adminBaseUrl });
  } else if (channel === 'teams') {
    payload = buildTeamsApprovalPayload(approval, { adminBaseUrl });
  } else if (channel === 'webhook') {
    payload = {
      event: 'kernel.approval.requested',
      schemaVersion: 1,
      approval,
      ...(adminBaseUrl
        ? {
            reviewUrl: `${adminBaseUrl.replace(/\/$/, '')}/governance?approval=${encodeURIComponent(approval.id)}`,
          }
        : {}),
    };
  } else {
    throw new Error(`Unsupported approval escalation channel: ${channel}`);
  }

  const rawBody = JSON.stringify(payload);
  const timestamp = String(Math.floor(Date.now() / 1000));
  const headers = {
    'content-type': 'application/json',
    'x-stateset-event': 'kernel.approval.requested',
    'x-stateset-timestamp': timestamp,
  };
  if (signingSecret) {
    const sig = createHmac('sha256', signingSecret).update(`${timestamp}.${rawBody}`).digest('hex');
    headers['x-stateset-signature'] = `t=${timestamp},v1=${sig}`;
  }

  const response = await fetchImpl(url, {
    method: 'POST',
    headers,
    body: rawBody,
    redirect: 'error',
    signal: AbortSignal.timeout(timeoutMs),
  });
  if (!response.ok) {
    throw new Error(`Approval escalation delivery failed with HTTP ${response.status}`);
  }
  return {
    delivered: true,
    channel,
    approvalId: approval.id,
    status: response.status,
  };
}
