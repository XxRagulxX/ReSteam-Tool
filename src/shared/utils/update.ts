import { invoke } from '@/shared/utils/invoke'

export async function isPortableCheck() {
  try {
    return await invoke<boolean>('is_portable')
  } catch (error) {
    console.error('Error in (isPortableCheck):', error)
    return false
  }
}

export async function canAutoUpdateCheck() {
  try {
    return await invoke<boolean>('can_auto_update')
  } catch (error) {
    console.error('Error in (canAutoUpdateCheck):', error)
    return false
  }
}

const KEYS_TO_PRESERVE = [
  'sgi-theme',
  'closeToTrayNotified',
  'seenNotifications',
  'dismissedBanners',
  'hasUpdated',
]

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

const LEGACY_MIGRATION_KEYS_TO_PRESERVE = ['licenseKey']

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

  await clearDataPreserving(LEGACY_MIGRATION_KEYS_TO_PRESERVE)
  return true
}
