import type { InventoryItem } from '../types'
import type { FilterKey } from '../components/InventoryFilterPanel'
import { useMemo } from 'react'

const TYPE_FILTER_TO_ITEM_TYPE: Partial<Record<FilterKey, string>> = {
  cards: 'item_class_2',
  backgrounds: 'item_class_3',
  emoticons: 'item_class_4',
  boosters: 'item_class_5',
  sale: 'item_class_10',
}

interface Params {
  items: InventoryItem[]
  searchQuery: string
  filterValues: Set<FilterKey>
  sortStyle: string
  isLocked: (assetid: string) => boolean
  selectedIds: Set<string>
}

export function useInventoryFiltering({
  items,
  searchQuery,
  filterValues,
  sortStyle,
  isLocked,
  selectedIds,
}: Params) {
  const filteredItems = useMemo(() => {
    let list = items

    const query = searchQuery.trim().toLowerCase()
    if (query) {
      list = list.filter(
        item =>
          item.fullName.toLowerCase().includes(query) || item.appName.toLowerCase().includes(query),
      )
    }

    if (!filterValues.has('locked')) {
      list = list.filter(item => !isLocked(item.assetid))
    }

    if (filterValues.size === 0) return list

    const dupeCounts: Record<string, number> = {}
    if (filterValues.has('dupes')) {
      for (const item of list) {
        dupeCounts[item.marketHashName] = (dupeCounts[item.marketHashName] ?? 0) + 1
      }
    }

    const activeTypeFilters = (Object.keys(TYPE_FILTER_TO_ITEM_TYPE) as FilterKey[]).filter(key =>
      filterValues.has(key),
    )
    const hasTypeFilter = activeTypeFilters.length > 0 || filterValues.has('foil')

    return list.filter(item => {
      if (hasTypeFilter) {
        const matchesType = activeTypeFilters.some(
          key => item.itemType === TYPE_FILTER_TO_ITEM_TYPE[key],
        )
        const matchesFoil = filterValues.has('foil') && item.foil
        if (!matchesType && !matchesFoil) return false
      }
      if (filterValues.has('badge') && !(item.badgeLevel > 0)) return false
      if (filterValues.has('dupes') && !(dupeCounts[item.marketHashName] > 1)) return false
      if (filterValues.has('locked') && !isLocked(item.assetid)) return false
      // Just the items ticked for "List selected", to review them before listing. Live, so
      // unticking one here drops it from view straight away.
      if (filterValues.has('selected') && !selectedIds.has(item.assetid)) return false
      return true
    })
  }, [items, searchQuery, filterValues, isLocked, selectedIds])

  const sortedItems = useMemo(() => {
    const list = [...filteredItems]
    switch (sortStyle) {
      case 'name-asc':
        return list.sort((a, b) => a.fullName.localeCompare(b.fullName))
      case 'name-desc':
        return list.sort((a, b) => b.fullName.localeCompare(a.fullName))
      case 'game-asc':
        return list.sort((a, b) => a.appName.localeCompare(b.appName))
      case 'game-desc':
        return list.sort((a, b) => b.appName.localeCompare(a.appName))
      case 'badge-desc':
        return list.sort((a, b) => (b.badgeLevel || 0) - (a.badgeLevel || 0))
      default:
        return list
    }
  }, [filteredItems, sortStyle])

  // Duplicate detection ignores active filters/search (a distinct, global "clean up my inventory"
  // action, not scoped to whatever's currently being browsed) and locked items (locking an item is
  // this feature's one "never sell this automatically" affordance) - mirrors `main`'s
  // `handleSellAllDupes`, which also groups the full list rather than the filtered view.
  const dupeCandidates = useMemo(() => {
    const groups = new Map<string, InventoryItem[]>()
    for (const item of items) {
      if (isLocked(item.assetid)) continue
      const group = groups.get(item.marketHashName) ?? []
      group.push(item)
      groups.set(item.marketHashName, group)
    }
    const dupes: InventoryItem[] = []
    for (const group of groups.values()) {
      if (group.length > 1) dupes.push(...group.slice(1))
    }
    return dupes
  }, [items, isLocked])

  return { filteredItems, sortedItems, dupeCandidates }
}
