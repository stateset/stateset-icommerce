'use client';

import dynamic from 'next/dynamic';

const GovernanceClient = dynamic(() => import('@/components/governance/governance-client'), {
  loading: () => (
    <div className="flex h-64 items-center justify-center">
      <div className="h-8 w-8 animate-spin rounded-full border-b-2 border-indigo-500" />
    </div>
  ),
  ssr: false,
});

export default function GovernancePage() {
  return <GovernanceClient />;
}
