import { STARTER_PLANS } from '@/lib/subscriptions-portal';

export default function SubscriptionsPortalPage() {
  return (
    <main className="mx-auto max-w-4xl px-6 py-12">
      <h1 className="text-3xl font-bold tracking-tight">{{STORE_NAME}} — Memberships & Plans</h1>
      <p className="mt-2 text-sm text-neutral-600">
        Recurring billing plans, dunning recovery visibility, and entitlement checks backed by
        StateSet iCommerce.
      </p>

      <div className="mt-8 grid gap-6 md:grid-cols-2">
        {STARTER_PLANS.map((plan) => (
          <section key={plan.code} className="rounded-lg border p-6">
            <h2 className="text-lg font-semibold">{plan.name}</h2>
            <p className="mt-2 font-mono text-2xl">
              ${plan.price} / {plan.billingInterval}
            </p>
            <p className="mt-1 text-xs text-neutral-500">{plan.trialDays}-day free trial</p>
            <ul className="mt-4 list-disc pl-5 text-sm">
              {plan.entitlements.map((ent) => (
                <li key={ent}>{ent}</li>
              ))}
            </ul>
          </section>
        ))}
      </div>
    </main>
  );
}
