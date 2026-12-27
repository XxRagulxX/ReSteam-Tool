import type { CardFarmingSettings, FarmingState, SteamCookies } from '../types'
import { useEffect } from 'react'
import { useCardFarmingStore } from '@/shared/stores/cardFarmingStore'
import { getAccountKey, useSessionStore } from '@/shared/stores/sessionStore'
import { useSteamCookiesStore } from '@/shared/stores/steamCookiesStore'
import { logFrontendInfo } from '@/shared/utils/frontendLogging'
import { invoke } from '@/shared/utils/invoke'
import { clearSavedSteamCookies } from '@/shared/utils/steamCommunitySessionExpired'

const AUTO_FARM_CHECK_INTERVAL_MS = 15 * 60 * 1000

export const useAutoFarmCards = () => {
  useEffect(() => {
    const check = async () => {
      const account = useSessionStore.getState().account
      if (!account) return
      if (useCardFarmingStore.getState().state.isFarming) return

      let manualCookies: SteamCookies | null = null
      if (account.mode !== 'agent') {
        const entry = useSteamCookiesStore.getState().entries[getAccountKey(account)]
        if (!entry?.isChecked || !entry.savedCookies) return
        manualCookies = entry.savedCookies as SteamCookies
      }

      try {
        const settings = await invoke<CardFarmingSettings>('get_card_farming_settings', {
          account,
        })
        if (!settings.autoFarmCards) return

        const state = await invoke<FarmingState>('start_farming', { account, manualCookies })
        useCardFarmingStore.getState().updateState(getAccountKey(account), state)
        logFrontendInfo('useAutoFarmCards', 'auto-started card farming')
      } catch (error) {
        console.error('Error in (useAutoFarmCards check):', error)
        const code = String(error)
        if (
          account.mode !== 'agent' &&
          (code === 'steam_community_session_expired' || code === 'steam_community_session_failed')
        ) {
          clearSavedSteamCookies(account)
        }
      }
    }

    check()
    const interval = setInterval(check, AUTO_FARM_CHECK_INTERVAL_MS)
    return () => clearInterval(interval)
  }, [])
}
