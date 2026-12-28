import { useCallback, useEffect } from 'react'
import { useLocation, useNavigate } from 'react-router-dom'
import { usePlatformStore } from '@/shared/stores/platformStore'
import { useSettingsModalStore } from '@/shared/stores/settingsModalStore'
import { useSidebarStore } from '@/shared/stores/sidebarStore'
import { countOpenModals, isAnyModalOpen } from '@/shared/utils/openModals'
import { navigateWithPageTransition } from '@/shared/utils/pageTransition'

const DASHBOARD_ROUTES = [
  '/dashboard',
  '/dashboard/idling',
  '/dashboard/favorites',
  '/dashboard/free-games',
  '/dashboard/card-farming',
  '/dashboard/achievement-unlocker',
  '/dashboard/auto-idle',
  '/dashboard/inventory-manager',
]

export const useDashboardShortcuts = () => {
  const navigate = useNavigate()
  const { pathname } = useLocation()

  const handleKeydown = useCallback(
    (e: KeyboardEvent) => {
      const target = e.target as HTMLElement
      if (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable)
        return

      if (!e.ctrlKey && !e.metaKey) return

      const isSettingsOpen = useSettingsModalStore.getState().isOpen

      if (e.key === ']' || e.key === '[') {
        if (isAnyModalOpen()) return
        e.preventDefault()
        const currentIndex = DASHBOARD_ROUTES.indexOf(pathname)
        const base = currentIndex === -1 ? 0 : currentIndex
        const delta = e.key === ']' ? 1 : -1
        const nextIndex = (base + delta + DASHBOARD_ROUTES.length) % DASHBOARD_ROUTES.length
        void navigateWithPageTransition(navigate, pathname, DASHBOARD_ROUTES[nextIndex])
        return
      }

      if (e.key === ',') {
        e.preventDefault()
        if (isSettingsOpen) {
          if (countOpenModals() === 1) useSettingsModalStore.getState().close()
        } else if (!isAnyModalOpen()) {
          useSettingsModalStore.getState().open()
        }
        return
      }

      const isMac = usePlatformStore.getState().currentOs === 'macos'
      if ((e.key === 'w' || e.key === 'W') && !e.shiftKey && (!isMac || e.ctrlKey)) {
        e.preventDefault()
        useSidebarStore.getState().toggle()
      }
    },
    [navigate, pathname],
  )

  useEffect(() => {
    document.addEventListener('keydown', handleKeydown)
    return () => document.removeEventListener('keydown', handleKeydown)
  }, [handleKeydown])
}
