import type { ProTier } from '@/shared/utils/subscriptionAccess'
import { create } from 'zustand'

interface ProModalStore {
  isOpen: boolean
  requiredTier: null
  open: () => void
  openWithTier: (_tier?: ProTier) => void
  close: () => void
}

// All features are free — modal no longer exists; store is a no-op stub so
// existing call sites compile without changes.
export const useProModalStore = create<ProModalStore>(() => ({
  isOpen: false,
  requiredTier: null,
  open: () => {},
  openWithTier: () => {},
  close: () => {},
}))
