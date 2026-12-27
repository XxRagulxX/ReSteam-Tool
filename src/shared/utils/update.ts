import { useUpdateStore } from '@/shared/stores/updateStore'
import { logFrontendInfo } from '@/shared/utils/frontendLogging'
import { invoke } from '@/shared/utils/invoke'

// The `major` flag `latest.json` carries isn't part of the Tauri updater plugin's own Update
// shape (see tauri.conf.json's `plugins.updater.endpoints`) - it's a field this project adds to
// drive silent-vs-opt-in install behavior, so it has to be fetched separately from the same file.
interface LatestManifest {
  version: string
  major: boolean
}

// Mirrors tauri.conf.json's `plugins.updater.endpoints` - GitHub primary, Cloudflare R2 fallback
// for regions where raw.githubusercontent.com is unreliable (confirmed via real-world testing,
// mainland China GFW DNS interference specifically targeting that host). This fetch is separate
// from the Tauri updater plugin's own endpoint-array fallback (used for `check()`/
// `downloadAndInstall()`) because `major` isn't part of the plugin's own `Update` shape, so the
// plugin's internal fallback logic can't cover it - the two URLs are duplicated here rather than
// shared with tauri.conf.json since the latter is plain JSON with no import mechanism.
export async function fetchLatest() {
  return null as LatestManifest | null
}

export async function isPortableCheck() {
  try {
    return await invoke<boolean>('is_portable')
  } catch (error) {
    console.error('Error in (isPortableCheck):', error)
    return false
  }
}

// Distinct from isPortableCheck() - a build can be "not portable" (uses app_data_dir) but still
// unable to self-update, e.g. a Linux deb/rpm install. Gates whether update-check UI/logic runs
// at all; see platform::can_auto_update's doc comment for why the two checks diverge on Linux.
export async function canAutoUpdateCheck() {
  try {
    return await invoke<boolean>('can_auto_update')
  } catch (error) {
    console.error('Error in (canAutoUpdateCheck):', error)
    return false
  }
}

// Keys a major update's data reset should carry across relaunch, e.g. so the changelog still
// shows and the user isn't re-flagged as first-time. These are the rewrite's own current key
// names (`sgi-theme`/`closeToTrayNotified`, see `theme/applyTheme.ts`/`useTitlebar.ts`) - not
// `main`'s old ones, which this app no longer reads under those names at all.
const KEYS_TO_PRESERVE = [
  'sgi-theme',
  'closeToTrayNotified',
  'seenNotifications',
  'dismissedBanners',
  'hasUpdated',
]

// Clears local/session storage, preserving an allowlist of keys. `main`'s major-update equivalent
// also invokes `delete_all_cache_files` to wipe the on-disk cache directory - this rewrite's
// on-disk cache wipe instead runs once at Rust startup for any pre-6.0.0 upgrade regardless of
// this flow (see `legacy_migration.rs`), so this stays storage-only.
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

// Clears local/session storage before a major-version relaunch, preserving `KEYS_TO_PRESERVE`.
export async function preserveKeysAndClearData() {
  await clearDataPreserving(KEYS_TO_PRESERVE)
}

// Keys a one-off pre-6.0.0 migration should carry over, since they cause no compatibility issues
// and losing them costs the user real effort to restore - currently just `licenseKey` (a Pro
// license the user would otherwise have to look up again). Deliberately not the same allowlist as
// `KEYS_TO_PRESERVE`: this runs once on a genuinely fresh v6 environment (see
// `useLegacyMigrationCleanup.ts`), so there's nothing meaningful yet under the rewrite's own
// preference keys to carry over - the point is a clean slate, not continuity.
const LEGACY_MIGRATION_KEYS_TO_PRESERVE = ['licenseKey']

// Keys only a pre-6.0.0 release ever wrote, which is how we tell a real old profile apart from a v6
// one. The backend's "migrated" flag can't: it only means this cache directory had no marker, which
// is also true of a portable build run from a new folder. Every copy of the app on a machine shares
// one WebView2 profile while each portable folder has its own cache directory, so without this check
// a new portable folder wipes the signed-in accounts of every other copy. Never add a key the current
// app writes, or that wipe comes back.
const PRE_V6_ONLY_KEYS = [
  'userSummary',
  'freeGamesIds',
  'searchQueries',
  'sortStyle',
  'inventorySortStyle',
  'lockedTradingCards',
  'minToTrayNotified',
]

// Clears local/session storage once for a user upgrading from any pre-6.0.0 release, preserving
// `LEGACY_MIGRATION_KEYS_TO_PRESERVE`, and returns whether it did. Called only on a launch the
// backend flagged via `was_legacy_migration_performed` (see `useLegacyMigrationCleanup.ts`).
export async function clearLegacyMigrationData() {
  if (!PRE_V6_ONLY_KEYS.some(key => localStorage.getItem(key) !== null)) return false

  await clearDataPreserving(LEGACY_MIGRATION_KEYS_TO_PRESERVE)
  return true
}

// Auto-updater removed — manual updates only via GitHub releases.
export async function checkForUpdate() {
  return null
}

export async function performUpdate(_update: unknown, _opts: { major: boolean }) {}

export async function retryUpdate() {
  dismissFailedUpdate()
}

// UpdateLoader's "Continue without updating" - closes the update screen and returns to the app.
// The titlebar's update button stays available (performUpdate's failure path sets it).
export function dismissFailedUpdate() {
  logFrontendInfo('update', 'user continued without updating')
  const store = useUpdateStore.getState()
  store.setUpdateFailed(false)
  store.setDownloadProgress(null)
  store.setIsUpdating(false)
}
