import { NextRequest, NextResponse } from 'next/server';
import { buildStorefrontPoppyManifest } from '@/lib/poppy.js';

export const dynamic = 'force-dynamic';

export async function GET(request: NextRequest) {
  const origin =
    process.env.NEXT_PUBLIC_SITE_URL ||
    `${request.nextUrl.protocol}//${request.nextUrl.host}`;

  const manifest = buildStorefrontPoppyManifest({ origin, env: process.env });
  return NextResponse.json(manifest, {
    status: 200,
    headers: {
      'Cache-Control': 'public, max-age=300',
      'X-Content-Type-Options': 'nosniff',
    },
  });
}
