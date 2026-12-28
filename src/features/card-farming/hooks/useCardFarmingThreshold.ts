import type { CardFarmingSettings } from '../types'
import { useCallback, useEffect, useRef, useState } from 'react'
import { useSessionStore } from '@/shared/stores/sessionStore'
import { useSettingsModalStore } from '@/shared/stores/settingsModalStore'
import { invoke } from '@/shared/utils/invoke'

// Reads hoursUntilFarmable from card-farming settings on mount and after the
// Settings modal closes (the same falling-edge pattern as InventoryManagerPage).
// Only used for queue-row labels ("accumulating" vs "waiting its turn") - the
// phase/scope logic itself lives entirely in the backend.
export const useCardFarmingThreshold = () => {
  const account = useSessionStore(state => state.account)
  const [hoursUntilFarmable, setHoursUntilFarmable] = useState<number | undefined>(undefined)

  const refresh = useCallback(async () => {
    if (!account) return
    try {
      const settings = await invoke<CardFarmingSettings>('get_card_farming_settings', { account })
      setHoursUntilFarmable(settings.hoursUntilFarmable)
    } catch (error) {
      console.error('Error in (get_card_farming_settings):', error)
    }
  }, [account])

  useEffect(() => {
    refresh()
  }, [refresh])

  const isSettingsModalOpen = useSettingsModalStore(state => state.isOpen)
  const wasOpenRef = useRef(false)
  useEffect(() => {
    if (wasOpenRef.current && !isSettingsModalOpen) {
      refresh()
    }
    wasOpenRef.current = isSettingsModalOpen
  }, [isSettingsModalOpen, refresh])

  return { hoursUntilFarmable }
}
