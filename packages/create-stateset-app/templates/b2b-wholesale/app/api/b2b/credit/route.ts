import { NextResponse } from 'next/server';
import { evaluateNetTermsCredit } from '@/lib/b2b-wholesale';

export async function POST(request: Request) {
  try {
    const body = await request.json();
    const decision = evaluateNetTermsCredit({
      creditLimit: body?.creditLimit ?? '0.00',
      currentBalance: body?.currentBalance ?? '0.00',
      orderTotal: body?.orderTotal ?? '0.00',
      terms: body?.terms ?? 'net_30',
    });
    return NextResponse.json(decision, { status: decision.approved ? 200 : 402 });
  } catch (err) {
    return NextResponse.json(
      { error: err instanceof Error ? err.message : 'Invalid credit evaluation request' },
      { status: 400 },
    );
  }
}
