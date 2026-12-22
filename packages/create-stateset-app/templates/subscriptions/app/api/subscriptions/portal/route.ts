import { NextResponse } from 'next/server';
import { hasSubscriptionEntitlement, summarizeDunningState } from '@/lib/subscriptions-portal';

export async function POST(request: Request) {
  try {
    const body = await request.json();
    const action = body?.action;
    if (action === 'check_entitlement') {
      return NextResponse.json({
        entitled: hasSubscriptionEntitlement(body.subscription, body.entitlement),
      });
    }
    if (action === 'dunning_status') {
      return NextResponse.json(summarizeDunningState(body.subscription));
    }
    return NextResponse.json({ error: `Unsupported portal action: ${action}` }, { status: 400 });
  } catch (err) {
    return NextResponse.json(
      { error: err instanceof Error ? err.message : 'Subscription portal error' },
      { status: 400 },
    );
  }
}
