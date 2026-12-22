import { DEFAULT_VOLUME_TIERS, PAYMENT_TERMS_DAYS } from '@/lib/b2b-wholesale';

export default function WholesalePortalPage() {
  return (
    <main className="mx-auto max-w-4xl px-6 py-12">
      <h1 className="text-3xl font-bold tracking-tight">{{STORE_NAME}} — B2B Wholesale Portal</h1>
      <p className="mt-2 text-sm text-neutral-600">
        Exact-decimal volume tiers, Net-15/30/60 credit terms, and purchase order checkout powered by
        StateSet iCommerce.
      </p>

      <section className="mt-8 rounded-lg border p-6">
        <h2 className="text-lg font-semibold">Volume Discount Tiers</h2>
        <ul className="mt-4 space-y-2 text-sm">
          {DEFAULT_VOLUME_TIERS.map((tier) => (
            <li key={tier.label} className="flex justify-between border-b pb-2">
              <span>{tier.label}</span>
              <span className="font-mono">
                {tier.minQty}+ units ({(tier.discountBps / 100).toFixed(2)}% off)
              </span>
            </li>
          ))}
        </ul>
      </section>

      <section className="mt-6 rounded-lg border p-6">
        <h2 className="text-lg font-semibold">Supported Payment Terms</h2>
        <p className="mt-2 font-mono text-sm">{Object.keys(PAYMENT_TERMS_DAYS).join(' · ')}</p>
      </section>
    </main>
  );
}
