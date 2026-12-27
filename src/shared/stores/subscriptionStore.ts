import type { ProTier } from '@/shared/utils/subscriptionAccess'
import { create } from 'zustand'

export interface SubscriptionDetails {
  email: string | null
  currentPeriodEnd: string | null
  cancelAtPeriodEnd: boolean | null
  status: string | null
  paymentProvider: string | null
}

interface SubscriptionStore {
  isSubscribed: boolean | null
  subscriptionTier: ProTier
  subscriptionDetails: SubscriptionDetails | null
  hydrated: boolean
  hydrate: () => void
}

// All features are free — store boots as gamer and never changes.
export const useSubscriptionStore = create<SubscriptionStore>(set => ({
  isSubscribed: true,
  subscriptionTier: 'gamer',
  subscriptionDetails: null,
  hydrated: true,
  hydrate: () => {
    set({
      isSubscribed: true,
      subscriptionTier: 'gamer',
      subscriptionDetails: null,
      hydrated: true,
    })
  },
}))

// All features are free — always returns gamer tier.
export const peekCachedSubscriptionTier = () => {
  return 'gamer' as ProTier
}
