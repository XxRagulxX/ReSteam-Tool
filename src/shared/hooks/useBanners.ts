import { useEffect, useState } from 'react'
import { logFrontendWarn } from '@/shared/utils/frontendLogging'
import { fetchRemoteJson } from '@/shared/utils/remoteFile'

export type BannerVariant = 'danger' | 'warning' | 'info' | 'success' | 'promo'
export type BannerDismissal = 'session' | 'permanent'

export type PromoColor =
  'purple' | 'blue' | 'red' | 'orange' | 'green' | 'gold' | 'black-gold' | 'rainbow'

export interface RemoteBannerDef {
  id: string
  variant: BannerVariant
  title?: string
  message: string
  ctaLabel?: string
  ctaUrl?: string
  asset?: string
  color?: PromoColor
  dismissal: BannerDismissal
  enabled: boolean
}

export interface ActiveBanner {
  id: string
  variant: BannerVariant
  title?: string
  message: string
  ctaLabel?: string
  ctaUrl?: string
  asset?: string
  color?: PromoColor
  dismissal: BannerDismissal
}

async function fetchRemoteBanner(
  setRemoteBanner: React.Dispatch<React.SetStateAction<RemoteBannerDef | null>>,
) {
  try {
    const data = (await fetchRemoteJson('banner.json')) as Partial<RemoteBannerDef> | null
    const banner = data?.id && data?.message ? (data as RemoteBannerDef) : null
    setRemoteBanner(banner)
  } catch (error) {
    logFrontendWarn('useBanners', 'remote banner fetch failed', { error: String(error) })
    setRemoteBanner(null)
  }
}

const DISMISSED_BANNERS_KEY = 'dismissedBanners'

function getPermanentlyDismissedBanners() {
  const stored = localStorage.getItem(DISMISSED_BANNERS_KEY)
  const dismissed: string[] = stored ? JSON.parse(stored) : []
  return dismissed
}

export function useBanners() {
  const [remoteBanner, setRemoteBanner] = useState<RemoteBannerDef | null>(null)
  const [sessionDismissed, setSessionDismissed] = useState<Set<string>>(new Set())
  const [permanentlyDismissed, setPermanentlyDismissed] = useState<string[]>([])
  const [ready, setReady] = useState(false)

  useEffect(() => {
    fetchRemoteBanner(setRemoteBanner)
  }, [])

  useEffect(() => {
    setPermanentlyDismissed(getPermanentlyDismissedBanners())
  }, [])

  useEffect(() => {
    const timer = setTimeout(() => setReady(true), 3000)
    return () => clearTimeout(timer)
  }, [])

  const eligibleRemoteBanner =
    remoteBanner?.enabled &&
    !sessionDismissed.has(remoteBanner.id) &&
    !permanentlyDismissed.includes(remoteBanner.id)
      ? remoteBanner
      : null

  const activeBanner: ActiveBanner | null = ready ? eligibleRemoteBanner : null

  const dismiss = (banner: ActiveBanner) => {
    if (banner.dismissal === 'permanent') {
      const updated = [...permanentlyDismissed, banner.id]
      setPermanentlyDismissed(updated)
      localStorage.setItem(DISMISSED_BANNERS_KEY, JSON.stringify(updated))
    } else {
      setSessionDismissed(prev => new Set(prev).add(banner.id))
    }
  }

  return { activeBanner, dismiss }
}
