import type { AchievementUnlockerSettings } from '../types'
import { useCallback, useState } from 'react'
import { resolveMaxConcurrentGames } from '../utils/resolveMaxConcurrentGames'
import { useAchievementUnlockerStore } from '@/shared/stores/achievementUnlockerStore'
import { useSessionStore } from '@/shared/stores/sessionStore'
import { invoke } from '@/shared/utils/invoke'

export const useAchievementUnlockerRun = () => {
  const account = useSessionStore(state => state.account)
  const state = useAchievementUnlockerStore(state => state.state)
  const [isStarting, setIsStarting] = useState(false)
  const [isStopping, setIsStopping] = useState(false)
  const [errorCode, setErrorCode] = useState<string | null>(null)

  const start = useCallback(async () => {
    if (!account) return
    setIsStarting(true)
    setErrorCode(null)
    try {
      const settings = await invoke<AchievementUnlockerSettings>(
        'get_achievement_unlocker_settings',
        { account },
      )
      const maxConcurrentGames = resolveMaxConcurrentGames(settings.multipleGames)
      await invoke('start_achievement_unlocker', { account, maxConcurrentGames })
    } catch (error) {
      console.error('Error in (start_achievement_unlocker):', error)
      setErrorCode(String(error))
    } finally {
      setIsStarting(false)
    }
  }, [account])

  const stop = useCallback(async () => {
    if (!account) return
    setIsStopping(true)
    setErrorCode(null)
    try {
      await invoke('stop_achievement_unlocker', { account })
    } catch (error) {
      console.error('Error in (stop_achievement_unlocker):', error)
      setErrorCode(String(error))
    } finally {
      setIsStopping(false)
    }
  }, [account])

  return { state, isStarting, isStopping, errorCode, start, stop }
}
