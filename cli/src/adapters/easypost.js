// EasyPost REST v2. Rates identify the upstream shipment on which postage must be bought.
export class EasyPostAdapter {
  constructor({ apiKey, fetchImpl = globalThis.fetch }) {
    if (!apiKey) throw new TypeError('An EasyPost API key is required');
    this.fetch = fetchImpl;
    this.authorization = 'Basic ' + Buffer.from(apiKey + ':').toString('base64');
  }
  async request(method, path, body, idempotencyKey) {
    const response = await this.fetch('https://api.easypost.com/v2' + path, {
      method,
      redirect: 'error',
      signal: AbortSignal.timeout(30_000),
      headers: {
        authorization: this.authorization,
        'content-type': 'application/json',
        ...(idempotencyKey ? { 'Idempotency-Key': idempotencyKey } : {}),
      },
      ...(body ? { body: JSON.stringify(body) } : {}),
    });
    if (!response.ok) throw new Error('EasyPost request failed with status ' + response.status);
    return response.json();
  }
  rate(id) {
    return this.request('GET', '/rates/' + encodeURIComponent(id));
  }
  quote(shipment, key) {
    return this.request('POST', '/shipments', { shipment }, key);
  }
  buy(shipment, rate, key) {
    return this.request(
      'POST',
      '/shipments/' + encodeURIComponent(shipment) + '/buy',
      { rate: { id: rate } },
      key,
    );
  }
  shipment(id) {
    return this.request('GET', '/shipments/' + encodeURIComponent(id));
  }
  refund(id, key) {
    return this.request('POST', '/shipments/' + encodeURIComponent(id) + '/refund', {}, key);
  }
  event(id) {
    return this.request('GET', '/events/' + encodeURIComponent(id));
  }
}
