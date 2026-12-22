import { NextResponse } from 'next/server';
import { STARTER_PLANS } from '@/lib/subscriptions-portal';

export async function GET() {
  return NextResponse.json({
    store: '{{STORE_NAME}}',
    plans: STARTER_PLANS,
  });
}
