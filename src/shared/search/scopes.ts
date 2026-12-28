import { useLocation } from 'react-router-dom'
import { useSearchStore } from '@/shared/stores/searchStore'

export type SearchScopeId =
  'games' | 'favorites' | 'achievementUnlocker' | 'autoIdle' | 'cardFarming'

interface SearchScopeConfig {
  id: SearchScopeId
  pathname: string
  labelKey: string
}

const SEARCH_SCOPES: SearchScopeConfig[] = [
  { id: 'games', pathname: '/dashboard', labelKey: 'dashboard.sidebar.nav.games' },
  {
    id: 'favorites',
    pathname: '/dashboard/favorites',
    labelKey: 'dashboard.sidebar.nav.favorites',
  },
  {
    id: 'achievementUnlocker',
    pathname: '/dashboard/achievement-unlocker',
    labelKey: 'dashboard.sidebar.nav.achievementUnlocker',
  },
  {
    id: 'autoIdle',
    pathname: '/dashboard/auto-idle',
    labelKey: 'dashboard.sidebar.nav.autoIdle',
  },
  {
    id: 'cardFarming',
    pathname: '/dashboard/card-farming',
    labelKey: 'dashboard.sidebar.nav.cardFarming',
  },
]

export function useActiveSearchScope() {
  const { pathname } = useLocation()
  const isActiveTabSearchable = useSearchStore(state => state.isActiveTabSearchable)
  const scope = SEARCH_SCOPES.find(scope => scope.pathname === pathname) ?? null
  return isActiveTabSearchable ? scope : null
}
