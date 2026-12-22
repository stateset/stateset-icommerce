import { NextResponse } from 'next/server';
import { calculateWholesaleQuote, evaluateNetTermsCredit } from '@/lib/b2b-wholesale';

export async function POST(request: Request) {
  try {
    const body = await request.json();
    const quote = calculateWholesaleQuote(body?.items);
    const credit = body?.creditLimit
      ? evaluateNetTermsCredit({
          creditLimit: body.creditLimit,
          currentBalance: body.currentBalance ?? '0.00',
          orderTotal: quote.total,
          terms: body.terms ?? 'net_30',
        })
      : null;

    return NextResponse.json({
      store: '{{STORE_NAME}}',
      quote,
      credit,
    });
  } catch (err) {
    return NextResponse.json(
      { error: err instanceof Error ? err.message : 'Failed to calculate wholesale quote' },
      { status: 400 },
    );
  }
}
