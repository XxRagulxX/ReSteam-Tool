import type { LocalSteamUser } from '@/features/local-sign-in/types'
import type { AccountKey, SignedInAccount } from '@/shared/stores/sessionStore'
import { useEffect, useState } from 'react'
import { useLocation, useNavigate } from 'react-router-dom'
import {
  clearPersistedAccount,
  loadPersistedAccounts,
  useSessionStore,
} from '@/shared/stores/sessionStore'
import { invoke } from '@/shared/utils/invoke'

export type BootstrapPhase = 'checking' | 'idle'

class PermanentResumeFailure extends Error {}

const BOOT_RESUME_TIMEOUT_MS = 4000
const BOOT_RESUME_GRACE_MS = 1500

async function resumeAccount(account: SignedInAccount) {
  if (account.mode === 'agent') {
    let resumed: boolean
    try {
      resumed = await invoke<boolean>('agent_login_with_token', {
        username: account.username,
      })
    } catch (error) {
      if (error === 'agent_no_saved_credentials') {
        throw new PermanentResumeFailure('agent_no_saved_credentials')
      }
      throw error
    }
    if (!resumed) {
      throw new Error('agent_resume_failed')
    }
  } else {
    const users = await invoke<LocalSteamUser[]>('get_users')
    if (!users.some(user => user.steamId === account.steamId)) {
      throw new PermanentResumeFailure('local_account_not_found')
    }
  }
}

function resumeWithOutcome(account: SignedInAccount) {
  return resumeAccount(account).then(
    () => ({ status: 'resumed' as const }),
    error => ({ status: 'failed' as const, error }),
  )
}

function logAndMaybeClearOnFailure(key: AccountKey, error: unknown) {
  const reason = error instanceof Error ? error.message : error
  console.error(`Error resuming persisted session for ${key}:`, reason)
  if (error instanceof PermanentResumeFailure) {
    clearPersistedAccount(key)
  }
}

export const useSessionBootstrap = () => {
  const [phase, setPhase] = useState<BootstrapPhase>('checking')
  const navigate = useNavigate()
  const { pathname } = useLocation()

  useEffect(() => {
    let cancelled = false

    const bootstrap = async () => {
      const { accounts: persisted, activeKey } = loadPersistedAccounts()
      const entries = Object.entries(persisted) as [AccountKey, SignedInAccount][]
      if (entries.length === 0) {
        if (!cancelled) setPhase('idle')
        return
      }

      const pending = entries.map(([key, account]) => ({
        key,
        account,
        result: resumeWithOutcome(account),
      }))

      const timedOut = Symbol('boot-resume-timeout')
      const timeoutPromise = new Promise<typeof timedOut>(resolve =>
        setTimeout(() => resolve(timedOut), BOOT_RESUME_TIMEOUT_MS),
      )

      const raced = await Promise.all(pending.map(p => Promise.race([p.result, timeoutPromise])))

      if (cancelled) return

      const resumed: Record<AccountKey, SignedInAccount> = {}
      let stragglers: typeof pending = []

      pending.forEach((p, index) => {
        const outcome = raced[index]
        if (outcome === timedOut) {
          stragglers.push(p)
        } else if (outcome.status === 'resumed') {
          resumed[p.key] = p.account
        } else {
          logAndMaybeClearOnFailure(p.key, outcome.error)
        }
      })

      if (Object.keys(resumed).length === 0 && stragglers.length > 0) {
        const graceTimedOut = Symbol('boot-resume-grace-timeout')
        const graceTimeoutPromise = new Promise<typeof graceTimedOut>(resolve =>
          setTimeout(() => resolve(graceTimedOut), BOOT_RESUME_GRACE_MS),
        )
        const graceRaced = await Promise.all(
          stragglers.map(p => Promise.race([p.result, graceTimeoutPromise])),
        )

        if (cancelled) return

        const stillPending: typeof stragglers = []
        stragglers.forEach((p, index) => {
          const outcome = graceRaced[index]
          if (outcome === graceTimedOut) {
            stillPending.push(p)
          } else if (outcome.status === 'resumed') {
            resumed[p.key] = p.account
          } else {
            logAndMaybeClearOnFailure(p.key, outcome.error)
          }
        })
        stragglers = stillPending
      }

      if (Object.keys(resumed).length > 0) {
        useSessionStore.getState().hydrateAccounts(resumed, activeKey)
        if (!pathname.startsWith('/dashboard')) {
          try {
            navigate('/dashboard', { replace: true })
          } catch (error) {
            console.error('Error navigating to /dashboard after session resume:', error)
          }
        }
      }
      if (cancelled) return
      setPhase('idle')

      if (stragglers.length > 0) {
        Promise.all(stragglers.map(p => p.result)).then(results => {
          if (cancelled) return
          const lateResumed: Record<AccountKey, SignedInAccount> = {}
          stragglers.forEach((p, index) => {
            const outcome = results[index]
            if (outcome.status === 'resumed') {
              lateResumed[p.key] = p.account
            } else {
              logAndMaybeClearOnFailure(p.key, outcome.error)
            }
          })
          if (Object.keys(lateResumed).length > 0) {
            useSessionStore.getState().hydrateAccounts(lateResumed, activeKey)
            if (!pathname.startsWith('/dashboard')) {
              navigate('/dashboard', { replace: true })
            }
          }
        })
      }
    }

    bootstrap()
    return () => {
      cancelled = true
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  return phase
}
