import type { AchievementUnlockerSettings } from '@/features/achievement-unlocker/types'
import { useEffect } from 'react'
import { resolveMaxConcurrentGames } from '@/features/achievement-unlocker/utils/resolveMaxConcurrentGames'
import { useAchievementUnlockerStore } from '@/shared/stores/achievementUnlockerStore'
import { useSessionStore } from '@/shared/stores/sessionStore'
import { invoke } from '@/shared/utils/invoke'

export const useAchievementUnlockerConcurrencyGuard = () => {
  const accounts = useSessionStore(state => state.accounts)
  const entries = useAchievementUnlockerStore(state => state.entries)

  useEffect(() => {
    Object.entries(accounts)
      .filter(([key]) => entries[key]?.isRunning)
      .forEach(async ([, account]) => {
        try {
          const settings = await invoke<AchievementUnlockerSettings>(
            'get_achievement_unlocker_settings',
            { account },
          )
          const maxConcurrentGames = resolveMaxConcurrentGames(settings.multipleGames)
          await invoke('update_achievement_unlocker_concurrency', { account, maxConcurrentGames })
        } catch (error) {
          console.error(
            'Error in (update_achievement_unlocker_concurrency) for concurrency guard:',
            error,
          )
        }
      })
  }, [accounts, entries])
}
