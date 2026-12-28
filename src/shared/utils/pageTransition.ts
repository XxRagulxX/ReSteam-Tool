import type { SettingsTab } from '@/shared/stores/settingsModalStore'
import type { NavigateFunction } from 'react-router-dom'
import { flushSync } from 'react-dom'
import { usePlatformStore } from '@/shared/stores/platformStore'
import { useSettingsModalStore } from '@/shared/stores/settingsModalStore'

const SCOPE_ATTR = 'data-view-transition'

export type TransitionScope = 'page' | 'settings' | 'tabs' | 'achievement-manager'

const canTransition = () =>
  typeof document.startViewTransition === 'function' &&
  usePlatformStore.getState().forceReducedMotion !== true &&
  !window.matchMedia('(prefers-reduced-motion: reduce)').matches

let latestTransition: ViewTransition | null = null

const runTransition = (scope: TransitionScope, update: () => Promise<void> | void) => {
  if (!canTransition()) return Promise.resolve(update())

  const root = document.documentElement
  root.setAttribute(SCOPE_ATTR, scope)
  const transition = document.startViewTransition(update)
  latestTransition = transition
  transition.finished
    .catch(() => {})
    .finally(() => {
      if (latestTransition === transition) {
        root.removeAttribute(SCOPE_ATTR)
        latestTransition = null
      }
    })
  return transition.updateCallbackDone.catch(() => {})
}

// Page-to-page navigation with a view transition crossfade.
export const navigateWithPageTransition = (
  navigate: NavigateFunction,
  currentPath: string,
  href: string,
  beforeNavigate?: () => void,
) => {
  if (currentPath === href) {
    if (!beforeNavigate) return Promise.resolve()
    return runTransition('page', () => {
      flushSync(beforeNavigate)
    })
  }
  return runTransition('page', () => {
    if (beforeNavigate) flushSync(beforeNavigate)
    navigate(href)
  })
}

export const switchViewWithTransition = (scope: TransitionScope, update: () => void) => {
  void runTransition(scope, () => {
    flushSync(update)
  })
}

export const switchSettingsTab = (tab: SettingsTab) => {
  if (useSettingsModalStore.getState().activeTab === tab) return
  switchViewWithTransition('settings', () => useSettingsModalStore.getState().setActiveTab(tab))
}
