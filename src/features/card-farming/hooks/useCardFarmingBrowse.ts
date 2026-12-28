import type { CardFarmingWhitelistEntry, GameWithDrops } from '../types'
import { useMemo } from 'react'
import { sortGamesWithDrops } from '../utils/sortGamesWithDrops'
import type { CardFarmingSortStyle } from '../utils/sortGamesWithDrops'
import { searchGames } from '@/shared/search/fuzzySearch'

interface UseCardFarmingBrowseInput {
  browseGames: GameWithDrops[]
  blacklistedDropGames: GameWithDrops[]
  whitelist: CardFarmingWhitelistEntry[]
  sortStyle: CardFarmingSortStyle
  searchQuery: string
}

// Derives the four browse-related derived sets from raw data: sorted, then filtered
// by search, plus the whitelist membership set and the app-id-keyed drops map shared
// by the whitelist and blacklist grids. Extracted from CardFarmingPage so the
// component body is not cluttered with memo declarations.
export const useCardFarmingBrowse = ({
  browseGames,
  blacklistedDropGames,
  whitelist,
  sortStyle,
  searchQuery,
}: UseCardFarmingBrowseInput) => {
  const sortedBrowseGames = useMemo(
    () => sortGamesWithDrops(browseGames, sortStyle),
    [browseGames, sortStyle],
  )

  const filteredBrowseGames = useMemo(
    () => searchGames(sortedBrowseGames, searchQuery),
    [sortedBrowseGames, searchQuery],
  )

  const whitelistedAppIds = useMemo(
    () => new Set(whitelist.map(game => game.appId)),
    [whitelist],
  )

  const dropsByAppId = useMemo(
    () => new Map([...browseGames, ...blacklistedDropGames].map(game => [game.appId, game])),
    [browseGames, blacklistedDropGames],
  )

  return { sortedBrowseGames, filteredBrowseGames, whitelistedAppIds, dropsByAppId }
}
