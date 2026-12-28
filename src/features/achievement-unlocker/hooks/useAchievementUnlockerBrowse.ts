import type { OwnedGame } from '@/features/games-list/types'
import type { AchievementUnlockerEntry } from '../types'
import { useMemo } from 'react'
import { useTranslation } from 'react-i18next'
import { useOwnedGameSort } from '@/shared/hooks/useOwnedGameSort'
import { searchGames } from '@/shared/search/fuzzySearch'
import { useSearchStore } from '@/shared/stores/searchStore'
import { useSortPreferencesStore } from '@/shared/stores/sortPreferencesStore'
import { sortOwnedGames } from '@/shared/utils/sortOwnedGames'

interface UseAchievementUnlockerBrowseInput {
  games: OwnedGame[]
  queue: AchievementUnlockerEntry[]
}

export const useAchievementUnlockerBrowse = ({ games, queue }: UseAchievementUnlockerBrowseInput) => {
  const { i18n } = useTranslation()
  const searchQuery = useSearchStore(state => state.queries.achievementUnlocker ?? '')
  const sortStyle = useSortPreferencesStore(state => state.achievementUnlocker)
  const setSortStyle = useSortPreferencesStore(state => state.setSortPreference)
  const { options: sortStyleOptions, effectiveStyle: effectiveSortStyle } = useOwnedGameSort(sortStyle)
  const sortedGames = useMemo(
    () => sortOwnedGames(games, effectiveSortStyle, i18n.language),
    [games, effectiveSortStyle, i18n.language],
  )
  const filteredGames = useMemo(
    () => searchGames(sortedGames, searchQuery),
    [sortedGames, searchQuery],
  )
  const queuedAppIds = useMemo(() => new Set(queue.map(game => game.appId)), [queue])
  const addableGames = useMemo(
    () => filteredGames.filter(game => !queuedAppIds.has(game.appId)),
    [filteredGames, queuedAppIds],
  )
  return { sortedGames, filteredGames, queuedAppIds, addableGames, sortStyleOptions, effectiveSortStyle, setSortStyle }
}
