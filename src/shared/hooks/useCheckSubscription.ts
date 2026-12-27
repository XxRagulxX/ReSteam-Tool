import { useEffect } from 'react'
import { applySubscriptionResult } from '@/shared/utils/subscriptionApi'

// All features are free — no remote license check needed.
export function useCheckSubscription() {
  useEffect(() => {
    applySubscriptionResult({ status: 'active', tier: 'gamer' })
  }, [])
}
