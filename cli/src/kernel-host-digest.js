import { createHash } from 'node:crypto';

// Canonical JSON for the already validated host arguments. Reject lossy
// values instead of binding a different request from the one the driver sees.
function encode(value, active) {
  if (value === null || typeof value === 'boolean' || typeof value === 'string') {
    return JSON.stringify(value);
  }
  if (
    typeof value === 'number' &&
    Number.isFinite(value) &&
    (!Number.isInteger(value) || Number.isSafeInteger(value))
  ) {
    return JSON.stringify(value);
  }
  if (typeof value !== 'object' || active.has(value)) {
    throw new TypeError('Host effect arguments must be finite, acyclic JSON values');
  }
  active.add(value);
  let json;
  if (Array.isArray(value)) {
    const members = [];
    for (let i = 0; i < value.length; i++) {
      if (!Object.hasOwn(value, i)) throw new TypeError('Sparse host effect arrays are invalid');
      members.push(encode(value[i], active));
    }
    json = '[' + members.join(',') + ']';
  } else {
    const proto = Object.getPrototypeOf(value);
    if (proto !== Object.prototype && proto !== null) {
      throw new TypeError('Host effect arguments must use plain JSON objects');
    }
    json =
      '{' +
      Object.keys(value)
        .sort()
        .map((key) => JSON.stringify(key) + ':' + encode(value[key], active))
        .join(',') +
      '}';
  }
  active.delete(value);
  return json;
}

export function hostEffectDigest(value) {
  return createHash('sha256').update(encode(value, new Set())).digest('hex');
}
