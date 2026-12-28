const KEYS_TO_PRESERVE = ['sgi-theme', 'closeToTrayNotified', 'hasUpdated']

async function clearDataPreserving(keysToPreserve: string[]) {
  try {
    const preserved: Record<string, string> = {}
    for (const key of keysToPreserve) {
      const value = localStorage.getItem(key)
      if (value) preserved[key] = value
    }

    localStorage.clear()
    sessionStorage.clear()

    for (const [key, value] of Object.entries(preserved)) {
      localStorage.setItem(key, value)
    }
  } catch (error) {
    console.error('Error in (clearDataPreserving):', error)
  }
}

export async function preserveKeysAndClearData() {
  await clearDataPreserving(KEYS_TO_PRESERVE)
}

const PRE_V6_ONLY_KEYS = [
  'userSummary',
  'freeGamesIds',
  'searchQueries',
  'sortStyle',
  'inventorySortStyle',
  'lockedTradingCards',
  'minToTrayNotified',
]

export async function clearLegacyMigrationData() {
  if (!PRE_V6_ONLY_KEYS.some(key => localStorage.getItem(key) !== null)) return false

  await clearDataPreserving([])
  return true
}
