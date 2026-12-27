import type { AccountKey } from '@/shared/stores/sessionStore'
import { useAccountSummaryStore } from '@/shared/stores/accountSummaryStore'
import { useAchievementUnlockerStore } from '@/shared/stores/achievementUnlockerStore'
import { useAgentReauthStore } from '@/shared/stores/agentReauthStore'
import { useCardFarmingStore } from '@/shared/stores/cardFarmingStore'
import { useGamesListStore } from '@/shared/stores/gamesListStore'
import { useIdlingStore } from '@/shared/stores/idlingStore'
import { useSessionStore } from '@/shared/stores/sessionStore'
import { logFrontendInfo } from '@/shared/utils/frontendLogging'
import { invoke } from '@/shared/utils/invoke'

export async function signOutAccount(key: AccountKey) {
  const account = useSessionStore.getState().accounts[key]
  let cleanupFailed = false

  if (account) {
    const automationAlreadyStopped = useAgentReauthStore.getState().needsReauth(key)
    const stopResults = automationAlreadyStopped
      ? []
      : await Promise.allSettled([
          invoke('stop_farming', { account }),
          invoke('stop_achievement_unlocker', { account }),
        ])
    for (const result of stopResults) {
      if (result.status === 'rejected') {
        console.error('Error stopping automation during sign-out:', result.reason)
        cleanupFailed = true
      }
    }

    try {
      if (account.mode === 'agent') {
        await invoke('agent_logout', { username: account.username })
      } else {
        await invoke('stop_all_idling', { account })
      }
    } catch (error) {
      console.error('Error signing out account:', error)
      cleanupFailed = true
    }
  }

  useIdlingStore.getState().clearEntry(key)
  useGamesListStore.getState().clearEntry(key)
  useCardFarmingStore.getState().clearEntry(key)
  useAchievementUnlockerStore.getState().clearEntry(key)
  useAccountSummaryStore.getState().clearSummary(key)
  useAgentReauthStore.getState().clear(key)
  useSessionStore.getState().clearAccount(key)

  const accountsRemaining = Object.keys(useSessionStore.getState().accounts).length
  logFrontendInfo('signOutAccount', 'account signed out', {
    mode: account?.mode ?? null,
    accountsRemaining,
  })
  if (accountsRemaining === 0) {
    try {
      await invoke('kill_all_steam_utility_processes')
    } catch (error) {
      console.error('Error in (kill_all_steam_utility_processes):', error)
      cleanupFailed = true
    }
  }

  return { accountsRemaining, cleanupFailed }
}
