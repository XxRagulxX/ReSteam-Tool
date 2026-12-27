import type { SignedInAccount } from '@/shared/stores/sessionStore'
import type { SteamCookiesLike } from '@/shared/stores/steamCookiesStore'
import { useEffect, useRef, useState } from 'react'
import { useSavedSteamCookies } from './useSavedSteamCookies'
import { getAccountKey } from '@/shared/stores/sessionStore'

export function useAutoConnectSteamCookies<T extends SteamCookiesLike>(
  account: SignedInAccount | null,
  connect: (manualCookies: T | undefined) => Promise<boolean>,
) {
  const { savedCookies, isLoaded } = useSavedSteamCookies<T>()
  const attemptedKeyRef = useRef<string | null>(null)
  const [isAutoConnecting, setIsAutoConnecting] = useState(false)

  useEffect(() => {
    if (!account || !isLoaded) return
    const accountKey = getAccountKey(account)
    if (attemptedKeyRef.current === accountKey) return
    attemptedKeyRef.current = accountKey

    if (account.mode === 'agent') {
      setIsAutoConnecting(true)
      connect(undefined).finally(() => setIsAutoConnecting(false))
      return
    }
    if (savedCookies) {
      setIsAutoConnecting(true)
      connect(savedCookies).finally(() => setIsAutoConnecting(false))
    }
  }, [account, isLoaded, savedCookies, connect])

  return { isChecking: !isLoaded, isAutoConnecting }
}
