import type { IdleSetResult } from '@/features/idling/types'
import type { AccountKey, SignedInAccount } from '@/shared/stores/sessionStore'
import { useEffect, useRef } from 'react'
import { syncClaims } from '@/features/idling/hooks/useIdlingSync'
import { useIdlingStore } from '@/shared/stores/idlingStore'
import { useSessionStore } from '@/shared/stores/sessionStore'
import { invoke } from '@/shared/utils/invoke'

const STEAM_POLL_INTERVAL_MS = 10_000
const STEAM_POLL_TIMEOUT_MS = 5 * 60_000
const SETTLE_DELAY_MS = 15_000

const sleep = (ms: number) => new Promise(resolve => setTimeout(resolve, ms))

export const useAutoIdleStartup = () => {
  const accounts = useSessionStore(state => state.accounts)
  const setAppIds = useIdlingStore(state => state.setAppIds)
  const setClaimsByOwner = useIdlingStore(state => state.setClaimsByOwner)
  const startedKeysRef = useRef(new Set<AccountKey>())

  useEffect(() => {
    const start = async (key: AccountKey, account: SignedInAccount) => {
      try {
        if (account.mode === 'local') {
          let steamIsRunning = await invoke<boolean>('is_steam_running')
          const deadline = Date.now() + STEAM_POLL_TIMEOUT_MS
          while (!steamIsRunning && Date.now() < deadline) {
            await sleep(STEAM_POLL_INTERVAL_MS)
            steamIsRunning = await invoke<boolean>('is_steam_running')
          }
          if (!steamIsRunning) return
          await sleep(SETTLE_DELAY_MS)
        }

        const result = await invoke<IdleSetResult>('start_auto_idle_games', { account })
        setAppIds(key, result.appIds)
        syncClaims(key, account, setClaimsByOwner)
      } catch (error) {
        console.error('Error in (start_auto_idle_games):', error)
      }
    }

    for (const [key, account] of Object.entries(accounts)) {
      if (startedKeysRef.current.has(key)) continue
      startedKeysRef.current.add(key)
      start(key, account)
    }
  }, [accounts, setAppIds, setClaimsByOwner])
}
