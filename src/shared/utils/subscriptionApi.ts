import { useSubscriptionStore } from '@/shared/stores/subscriptionStore'

export interface SubscriptionApiResult {
  status?: string
  tier?: string
  created_at?: string
  email?: string
  current_period_end?: string
  cancel_at_period_end?: boolean
  payment_provider?: string
}

// All features are free — always resolve to gamer regardless of any API result.
export function applySubscriptionResult(_results?: SubscriptionApiResult) {
  useSubscriptionStore.setState({
    isSubscribed: true,
    subscriptionTier: 'gamer',
    subscriptionDetails: null,
  })
}

export function clearSubscription() {
  // All features are free — no-op.
}

export function resetSubscription() {
  // All features are free — keep gamer tier active across account changes.
  useSubscriptionStore.setState({ isSubscribed: true, subscriptionTier: 'gamer' })
}
