import type { Settings } from '@/features/settings/types'
import { useEffect } from 'react'
import { silentlyRefreshGamesList } from '@/features/games-list/hooks/useGamesListSync'
import { useAutoUpdateGamesListStore } from '@/shared/stores/autoUpdateGamesListStore'
import { useSessionStore } from '@/shared/stores/sessionStore'
import { invoke } from '@/shared/utils/invoke'

const OWN_KEY_INTERVAL_MS = 1 * 60 * 1000
const SHARED_KEY_INTERVAL_MS = 5 * 60 * 1000

export const useAutoUpdateGamesListStatus = () => {
  const account = useSessionStore(state => state.account)
  const enabled = useAutoUpdateGamesListStore(state => state.enabled)
  const hasCustomApiKey = useAutoUpdateGamesListStore(state => state.hasCustomApiKey)
  const setEnabled = useAutoUpdateGamesListStore(state => state.setEnabled)
  const setHasCustomApiKey = useAutoUpdateGamesListStore(state => state.setHasCustomApiKey)

  useEffect(() => {
    invoke<Settings>('get_settings')
      .then(settings => {
        setEnabled(settings.autoUpdateGamesList)
        setHasCustomApiKey(Boolean(settings.steamWebApiKey))
      })
      .catch(error => {
        console.error('Error in (get_settings) for auto-update-games-list hydration:', error)
      })
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  useEffect(() => {
    if (!enabled || !account) return

    const intervalMs = hasCustomApiKey ? OWN_KEY_INTERVAL_MS : SHARED_KEY_INTERVAL_MS
    const interval = setInterval(() => silentlyRefreshGamesList(account), intervalMs)
    return () => clearInterval(interval)
  }, [enabled, hasCustomApiKey, account])
}
