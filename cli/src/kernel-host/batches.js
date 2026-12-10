export const batchOperations = new Set(['a2a_batch_pay', 'a2a_batch_request_quotes']);
export async function runChildBatch(tool, args, ctx, identity) {
  const pay = tool === 'a2a_batch_pay';
  const entries = pay ? args.payments : args.requests;
  const concurrency = args.concurrency ?? 5;
  if (!Number.isInteger(concurrency) || concurrency < 1 || concurrency > 100)
    throw new Error('Invalid batch concurrency');
  const outcomes = new Array(entries.length);
  let next = 0;
  async function dispatch() {
    while (next < entries.length) {
      const index = next++;
      try {
        const child = await ctx.executeKernelChild(
          pay ? 'a2a_pay' : 'a2a_request_quote',
          entries[index],
          identity,
          index,
        );
        if (typeof child.receiptId !== 'string' || child.result?.success !== true)
          throw new Error('Child effect was not confirmed');
        outcomes[index] = { index, receipt_id: child.receiptId };
      } catch {
        outcomes[index] = { index, unconfirmed: true };
      }
    }
  }
  await Promise.all(Array.from({ length: Math.min(concurrency, entries.length) }, dispatch));
  return {
    success: outcomes.every((r) => !r.unconfirmed),
    count: outcomes.length,
    children: outcomes,
  };
}
