// A provider can finish an effect outside the commerce database. Its Ed25519
// acknowledgement binds the actual result to the scoped, single-use kernel claim.
import { createPublicKey, verify } from 'node:crypto';
import { hostEffectDigest } from '../kernel-host-digest.js';

const PROTOCOL = 'stateset.host-effect.v1';
const MAX_REPLY = 1_048_576;
const safeReference = /^[A-Za-z0-9_@.+:/=-]{1,256}$/;

function requiredString(value, field) {
  if (typeof value !== 'string' || !value.trim()) throw new Error(`Missing provider ${field}`);
  return value;
}

async function readReply(response) {
  if (
    !response.ok ||
    !response.body ||
    Number(response.headers.get('content-length')) > MAX_REPLY
  ) {
    throw new Error('Host effect provider returned an invalid acknowledgement');
  }
  const chunks = [];
  let size = 0;
  for await (const chunk of response.body) {
    size += chunk.length;
    if (size > MAX_REPLY) throw new Error('Host effect acknowledgement exceeds the size limit');
    chunks.push(chunk);
  }
  return JSON.parse(Buffer.concat(chunks).toString('utf8'));
}

export function prepareProvider(provider) {
  const url = new URL(requiredString(provider.url, 'URL'));
  if (url.protocol !== 'https:' || url.username || url.password || url.hash || url.search) {
    throw new Error('Host effect provider requires an operator-owned HTTPS endpoint');
  }
  const id = requiredString(provider.id, 'ID');
  const key = createPublicKey(requiredString(provider.publicKey, 'verification key'));
  if (key.asymmetricKeyType !== 'ed25519') throw new Error('Expected an Ed25519 provider key');
  const tokenEnv = requiredString(provider.tokenEnv, 'authorization token environment variable');
  if (!/^[A-Z][A-Z0-9_]+$/.test(tokenEnv)) throw new Error('Invalid provider token variable');
  const token = process.env[tokenEnv];
  if (!token) throw new Error('Configured host effect provider credential is unavailable');
  const publicBinding = {
    id,
    endpoint: url.href,
    protocol: PROTOCOL,
    key_digest: hostEffectDigest(key.export({ format: 'pem', type: 'spki' })),
  };
  return {
    publicBinding,
    async execute({ tool, args, scope, commandId, idempotencyKey, publicIntent }) {
      const request = {
        protocol: PROTOCOL,
        provider: id,
        tool,
        scope,
        command_id: commandId,
        idempotency_key: idempotencyKey,
        intent: publicIntent,
        args,
      };
      const requestDigest = hostEffectDigest(request);
      const response = await fetch(url, {
        method: 'POST',
        redirect: 'error',
        signal: AbortSignal.timeout(30_000),
        headers: {
          'content-type': 'application/json',
          authorization: `Bearer ${token}`,
          'idempotency-key': idempotencyKey,
        },
        body: JSON.stringify(request),
      });
      const { acknowledgement, signature, result } = await readReply(response);
      if (
        !acknowledgement ||
        acknowledgement.protocol !== PROTOCOL ||
        acknowledgement.request_digest !== requestDigest ||
        acknowledgement.result_digest !== hostEffectDigest(result) ||
        acknowledgement.status !== 'completed' ||
        typeof acknowledgement.reference !== 'string' ||
        !safeReference.test(acknowledgement.reference) ||
        typeof signature !== 'string' ||
        !/^[A-Za-z0-9+/]{86}==$/.test(signature) ||
        !verify(
          null,
          Buffer.from(PROTOCOL + '\n' + hostEffectDigest(acknowledgement)),
          key,
          Buffer.from(signature, 'base64'),
        )
      ) {
        throw new Error('Host effect provider did not confirm the authorized operation');
      }
      return {
        result,
        reference: acknowledgement.reference,
        childReceipts: acknowledgement.child_receipts ?? [],
      };
    },
  };
}
