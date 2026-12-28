import type { BadgeCraftRequest, CraftableBadge, InventoryItem, PriceData } from '../types'
import type { FilterKey } from './InventoryFilterPanel'
import { useCallback, useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { TbHammer, TbRefresh } from 'react-icons/tb'
import { useNavigate } from 'react-router-dom'
import { useBadgeCrafting } from '../hooks/useBadgeCrafting'
import { useInventory } from '../hooks/useInventory'
import { useInventoryFiltering } from '../hooks/useInventoryFiltering'
import { useInventorySelection } from '../hooks/useInventorySelection'
import { useLockedItems } from '../hooks/useLockedItems'
import { getCurrencyDecimalPlaces } from '../utils/currency'
import { errorMessageKey } from '../utils/errorMessageKey'
import { CraftAllModal } from './badges/CraftAllModal'
import { CraftBadgeDialog } from './badges/CraftBadgeDialog'
import { InventoryBadgesTab } from './badges/InventoryBadgesTab'
import { InventoryConnectPanel } from './InventoryConnectPanel'
import { InventoryEmptyBanner } from './InventoryEmptyBanner'
import { InventoryFilterPanel } from './InventoryFilterPanel'
import { InventoryItemGrid } from './InventoryItemGrid'
import { InventoryPageHeader } from './InventoryPageHeader'
import { InventorySkeleton } from './InventorySkeleton'
import { PriceOrderModal } from './PriceOrderModal'
import {
  Alert,
  Button,
  cn,
  Tab,
  TabIndicator,
  TabList,
  TabListContainer,
  TabPanel,
  TabsRoot,
  toast,
} from '@heroui/react'
import { PageBannerArea } from '@/shared/components/dashboard/PageBanner'
import { PageBody } from '@/shared/components/dashboard/PageBody'
import { CountChip } from '@/shared/components/dashboard/PageToolbar'
import { GameListTabPanel } from '@/shared/components/GameListTabPanel'
import { useAutoConnectSteamCookies } from '@/shared/hooks/useAutoConnectSteamCookies'
import { useSessionStore } from '@/shared/stores/sessionStore'
import { useSettingsModalStore } from '@/shared/stores/settingsModalStore'
import { useSortPreferencesStore } from '@/shared/stores/sortPreferencesStore'
import { switchViewWithTransition } from '@/shared/utils/pageTransition'

type InventoryTab = 'items' | 'badges'

// Steam Community inventory/market management - trading cards, backgrounds, emoticons, boosters,
// and sale items (see src-tauri/src/inventory/mod.rs's doc comment for why this isn't card-
// specific). Replaces the inventory-manager.tsx placeholder, the last one.
//
// Page-scoped for its own items/settings (no DashboardShell sync hook/shared store) - see
// useInventory's own doc comment for why. The credentials check itself is NOT page-scoped though -
// `useAutoConnectSteamCookies` now reads a check `useSteamCookiesSync` already ran once in
// DashboardShell (see steamCookiesStore's doc comment), so it can skip InventoryConnectPanel
// entirely for a gamer-tier agent-mode account or one with previously-saved cookies (silent
// `connect`) without a fresh per-visit round trip; everyone else sees the panel once the check
// (and any trusted auto-connect it fires) has genuinely settled, then the full browse/manage view -
// mirrors CardFarmingStartPanel's identical gamer-tier automatic-vs-manual cookie split
// (the same template every cookie-gated feature follows), applied here to a one-shot fetch instead
// of a background farming cycle.
//
// Two tabs: Items (everything above) and Badges (crafting game badges from complete card sets - see
// useBadgeCrafting and src-tauri/src/inventory/badges.rs). Both share the one connected session and
// the toolbar; the Badges tab only scans Steam when it's first opened. The open tab resets to Items
// on every visit, since Items is what most people come here for.
export const InventoryManagerPage = () => {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const account = useSessionStore(state => state.account)
  const openSettings = useSettingsModalStore(state => state.open)
  const isSettingsModalOpen = useSettingsModalStore(state => state.isOpen)
  const {
    items,
    settings,
    canAccessInventory,
    isInitializing,
    isFetching,
    isManualRefreshing,
    isListing,
    isRemovingListings,
    pricePendingIds,
    errorCode,
    connect,
    refresh,
    refreshSettings,
    fetchItemPrice,
    listItems,
    removeListings,
    reloadInventory,
    resolvedSteamId,
    getSessionArgs,
    toastActionError,
  } = useInventory()
  const badgeCrafting = useBadgeCrafting({
    getSessionArgs,
    toastActionError,
    resolvedSteamId,
    onInventoryChanged: reloadInventory,
  })
  const [activeTab, setActiveTab] = useState<InventoryTab>('items')
  const [craftTarget, setCraftTarget] = useState<CraftableBadge | null>(null)
  const [isCraftAllOpen, setIsCraftAllOpen] = useState(false)
  const { isLocked, toggleLock } = useLockedItems()
  const { isChecking, isAutoConnecting } = useAutoConnectSteamCookies(account, connect)
  const currency = settings?.currency ?? '1'
  const currencyDecimalPlaces = getCurrencyDecimalPlaces(currency)

  const [searchQuery, setSearchQuery] = useState('')
  // Persisted across navigation/reload/restart via `sortPreferencesStore` (localStorage) - see
  // GamesPage.tsx's identical wiring.
  const sortStyle = useSortPreferencesStore(state => state.inventory)
  const setSortPreference = useSortPreferencesStore(state => state.setSortPreference)
  const [filterValues, setFilterValues] = useState<Set<FilterKey>>(new Set())
  const [isSellingAll, setIsSellingAll] = useState(false)
  const [isSellingDupes, setIsSellingDupes] = useState(false)

  const {
    selectedIds,
    priceDrafts,
    priceModalAssetId,
    setPriceModalAssetId,
    selectedCount,
    priceModalItem,
    toggleSelect,
    setPriceDraft,
    handleOpenPriceModal,
    handlePickPrice,
    clearSelection,
    removeFromSelection,
  } = useInventorySelection({ items, fetchItemPrice })

  const { filteredItems, sortedItems, dupeCandidates } = useInventoryFiltering({
    items,
    searchQuery,
    filterValues,
    sortStyle,
    isLocked,
    selectedIds,
  })

  useEffect(() => {
    if (!account) {
      navigate('/', { replace: true })
    }
  }, [account, navigate])

  // The Settings modal is an overlay (see useSettingsModalStore's doc comment), not a route change,
  // so this page never remounts while it's open - re-read this page's own settings copy on the
  // falling edge (modal just closed) so a price-adjustment/sell-limit/currency/sell-delay change
  // saved from the modal takes effect immediately instead of only after navigating away and back.
  const wasSettingsModalOpenRef = useRef(false)
  useEffect(() => {
    if (wasSettingsModalOpenRef.current && !isSettingsModalOpen) {
      refreshSettings()
    }
    wasSettingsModalOpenRef.current = isSettingsModalOpen
  }, [isSettingsModalOpen, refreshSettings])

  // Mirrors `main`'s handleSellSingleCard: a lock re-check (an item can be locked after being
  // priced/selected but before this fires) and priceAdjustment/sellLimit enforcement apply to every
  // listing path, not just the automatic sellCandidates flow - a manually entered price is still
  // adjusted and range-checked the same as an auto-filled one.
  const handleListSingle = useCallback(
    async (item: InventoryItem) => {
      const price = priceDrafts[item.assetid] ?? 0
      if (price <= 0) return
      if (isLocked(item.assetid)) {
        toast.warning(t('dashboard.inventoryManager.toasts.itemLocked'))
        return
      }
      const adjustedPrice = price + (settings?.priceAdjustment ?? 0)
      const sellLimit = settings?.sellLimit
      if (sellLimit && (adjustedPrice < sellLimit.min || adjustedPrice > sellLimit.max)) {
        toast.warning(
          t('dashboard.inventoryManager.toasts.priceOutOfRange', {
            price: adjustedPrice.toFixed(currencyDecimalPlaces),
            min: sellLimit.min.toFixed(currencyDecimalPlaces),
            max: sellLimit.max.toFixed(currencyDecimalPlaces),
          }),
        )
        return
      }
      await listItems([[item.assetid, adjustedPrice.toFixed(currencyDecimalPlaces)]])
      removeFromSelection([item.assetid])
    },
    [priceDrafts, listItems, currencyDecimalPlaces, isLocked, settings, t, removeFromSelection],
  )

  const handleListSelected = useCallback(async () => {
    const priceAdjustment = settings?.priceAdjustment ?? 0
    const sellLimit = settings?.sellLimit
    const candidateIds = Array.from(selectedIds).filter(id => (priceDrafts[id] ?? 0) > 0)

    const unlockedIds = candidateIds.filter(id => !isLocked(id))
    const lockedCount = candidateIds.length - unlockedIds.length
    if (lockedCount > 0) {
      toast.warning(t('dashboard.inventoryManager.toasts.skippedLocked', { count: lockedCount }))
    }

    const pairs: [string, string][] = []
    let skippedOutOfRange = 0
    for (const id of unlockedIds) {
      const adjustedPrice = priceDrafts[id] + priceAdjustment
      if (sellLimit && (adjustedPrice < sellLimit.min || adjustedPrice > sellLimit.max)) {
        skippedOutOfRange++
        continue
      }
      pairs.push([id, adjustedPrice.toFixed(currencyDecimalPlaces)])
    }
    if (skippedOutOfRange > 0) {
      toast.warning(
        t('dashboard.inventoryManager.toasts.skippedOutOfRange', { count: skippedOutOfRange }),
      )
    }

    if (pairs.length === 0) {
      if (candidateIds.length > 0)
        toast.warning(t('dashboard.inventoryManager.toasts.noneEligible'))
      return
    }
    await listItems(pairs, settings?.sellDelay)
    clearSelection()
  }, [selectedIds, priceDrafts, listItems, settings, isLocked, currencyDecimalPlaces, t, clearSelection])

  // Shared by "List all" (candidates = the currently filtered view, matching `main`'s own scoping)
  // and "List dupes" (candidates = dupeCandidates, ignores filters). A user-entered `priceDrafts`
  // value (from the price modal or manual input, whichever is why the card shows as selected) wins
  // over the auto-computed price - it's an explicit override, not just a selection side-effect, so
  // it must be honored here the same as it already is by handleListSingle/handleListSelected. Only
  // items with no draft fall back to fetching a price and applying this account's price
  // preference/adjustment. Either way, anything outside the configured sell-limit range is skipped,
  // then everything that qualified is listed in one batched `list_items` call (the backend spaces
  // the actual listing requests out by `settings.sellDelay` itself - see inventory/market.rs - so
  // this doesn't need its own per-item client-side delay loop the way `main`'s sequential version
  // did).
  const sellCandidates = useCallback(
    async (candidates: InventoryItem[]) => {
      if (!settings) return
      const pairs: [string, string][] = []
      const listedIds: string[] = []
      // Cache price per item name so duplicate copies reuse one fetch instead of one each.
      const priceCache = new Map<string, PriceData | undefined>()
      for (const item of candidates) {
        if (isLocked(item.assetid)) continue
        const customPrice = priceDrafts[item.assetid]
        if (customPrice > 0) {
          const finalPrice = customPrice + settings.priceAdjustment
          if (finalPrice < settings.sellLimit.min || finalPrice > settings.sellLimit.max) continue
          pairs.push([item.assetid, finalPrice.toFixed(currencyDecimalPlaces)])
          listedIds.push(item.assetid)
          continue
        }
        let priceData: PriceData | undefined
        if (priceCache.has(item.marketHashName)) {
          priceData = priceCache.get(item.marketHashName)
        } else {
          priceData = item.priceData
          if (!priceData) {
            try {
              priceData = (await fetchItemPrice(item, { silent: true })) ?? undefined
            } catch (error) {
              // Mirrors `main`'s sellCardsList: stop the whole batch the moment price-fetching hits
              // Steam's rate limit instead of hammering it again for every remaining candidate.
              if (String(error) === 'market_price_rate_limited') {
                toast.warning(t('dashboard.inventoryManager.errors.priceRateLimited'))
                break
              }
              priceCache.set(item.marketHashName, undefined)
              continue
            }
          }
          priceCache.set(item.marketHashName, priceData)
        }
        if (!priceData) continue
        const base =
          settings.pricePreference === 'lowestSellOrder'
            ? priceData.lowestSellOrder
            : (priceData.highestBuyOrder ?? priceData.lowestSellOrder)
        if (base === undefined) continue
        const finalPrice = base + settings.priceAdjustment
        if (finalPrice < settings.sellLimit.min || finalPrice > settings.sellLimit.max) continue
        pairs.push([item.assetid, finalPrice.toFixed(currencyDecimalPlaces)])
        listedIds.push(item.assetid)
      }
      if (pairs.length === 0) {
        toast.warning(t('dashboard.inventoryManager.toasts.noneEligible'))
        return
      }
      await listItems(pairs, settings.sellDelay)
      removeFromSelection(listedIds)
    },
    [settings, isLocked, priceDrafts, fetchItemPrice, listItems, t, currencyDecimalPlaces, removeFromSelection],
  )

  const handleSellAll = useCallback(async () => {
    setIsSellingAll(true)
    try {
      await sellCandidates(filteredItems)
    } finally {
      setIsSellingAll(false)
    }
  }, [filteredItems, sellCandidates])

  const handleSellDupes = useCallback(async () => {
    setIsSellingDupes(true)
    try {
      await sellCandidates(dupeCandidates)
    } finally {
      setIsSellingDupes(false)
    }
  }, [dupeCandidates, sellCandidates])

  // Single source of truth for "some bulk market action is in flight" - passed to both the header
  // (which also needs the individual flags below for each button's own spinner) and the item grid
  // (whose per-card "list single" button has no per-action flag of its own to check). See
  // InventoryPageHeader.tsx's doc comment on why this must gate every action, not just its own.
  // Crafting counts too: it uses up cards, so selling while a craft runs could list a card the
  // craft is about to need (or the other way round).
  const isBusy =
    isListing || isSellingAll || isSellingDupes || isRemovingListings || badgeCrafting.isCrafting

  const isShowingConnectPanel =
    !(isInitializing || isChecking || isAutoConnecting || isManualRefreshing) && !canAccessInventory

  // The Badges tab scans when it's first opened (and again only on an explicit rescan) - see
  // useBadgeCrafting's doc comment.
  const { hasScanned, isScanning, scan, craft } = badgeCrafting
  useEffect(() => {
    if (activeTab === 'badges' && canAccessInventory && !hasScanned && !isScanning) {
      scan()
    }
  }, [activeTab, canAccessInventory, hasScanned, isScanning, scan])

  const handleCraftAll = useCallback(
    (requests: BadgeCraftRequest[]) => {
      craft(requests)
    },
    [craft],
  )

  if (!account) {
    return null
  }

  return (
    <div className='flex h-full flex-col'>
      <PageBody>
        {/* Its action buttons are gated on `canAccessInventory` (see useInventory.ts's doc comment
            for why raw `hasLoaded` alone isn't sufficient). Left out entirely while the credentials
            prompt shows, which has its own settings button, since nothing in it can be used yet. */}
        <TabsRoot
          className='tabs-transition-area flex min-h-0 flex-1 flex-col'
          isDisabled={!canAccessInventory}
          selectedKey={activeTab}
          onSelectionChange={key =>
            switchViewWithTransition('tabs', () => setActiveTab(key as InventoryTab))
          }
        >
          {/* Hidden, not unmounted, while the credentials prompt shows (nothing in it can be used yet,
            and the prompt has its own settings button) - the tab list has to stay registered. */}
          <div className={cn(isShowingConnectPanel && 'hidden')}>
            <InventoryPageHeader
              activeTab={activeTab}
              badgeActions={
                <>
                  <Button
                    isDisabled={
                      badgeCrafting.badges.length === 0 || isBusy || badgeCrafting.isScanning
                    }
                    isPending={badgeCrafting.isCrafting}
                    variant='secondary'
                    onPress={() => setIsCraftAllOpen(true)}
                  >
                    <TbHammer fontSize={16} />
                    {t('dashboard.inventoryManager.badges.craftAll')}
                  </Button>
                  <Button
                    isIconOnly
                    aria-label={t('common.actions.refresh')}
                    isDisabled={isBusy}
                    isPending={badgeCrafting.isScanning}
                    variant='secondary'
                    onPress={scan}
                  >
                    <TbRefresh fontSize={18} />
                  </Button>
                </>
              }
              dupesCount={dupeCandidates.length}
              hasLoaded={canAccessInventory}
              isBusy={isBusy}
              isFetching={isFetching}
              isListing={isListing}
              isRemovingListings={isRemovingListings}
              isSellingAll={isSellingAll}
              isSellingDupes={isSellingDupes}
              itemCount={filteredItems.length}
              selectedCount={selectedCount}
              sellDelaySeconds={settings?.sellDelay ?? 10}
              onListSelected={handleListSelected}
              onOpenSettings={() => openSettings('inventoryManager')}
              onRefresh={refresh}
              onRemoveListings={removeListings}
              onSellAll={handleSellAll}
              onSellDupes={handleSellDupes}
              tabs={
                <TabListContainer className='shrink-0'>
                  <TabList aria-label={t('dashboard.sidebar.nav.inventoryManager')}>
                    <Tab className='gap-2 whitespace-nowrap' id='items'>
                      {t('dashboard.inventoryManager.tabs.items')}
                      {canAccessInventory && <CountChip count={filteredItems.length} />}
                      <TabIndicator />
                    </Tab>
                    <Tab className='gap-2 whitespace-nowrap' id='badges'>
                      {t('dashboard.inventoryManager.tabs.badges')}
                      {badgeCrafting.hasScanned && (
                        <CountChip count={badgeCrafting.badges.length} />
                      )}
                      <TabIndicator />
                    </Tab>
                  </TabList>
                </TabListContainer>
              }
            />
          </div>

          {canAccessInventory && errorCode && (
            <div className='px-6 pt-4'>
              <Alert status='danger'>
                <Alert.Indicator />
                <Alert.Content>
                  <Alert.Title>{t('dashboard.inventoryManager.errors.title')}</Alert.Title>
                  <Alert.Description>
                    {t(errorMessageKey(errorCode), { code: errorCode })}
                  </Alert.Description>
                </Alert.Content>
              </Alert>
            </div>
          )}

          {isInitializing || isChecking || isAutoConnecting || isManualRefreshing ? (
            // Folds the shared credentials check (and any trusted auto-connect attempt it kicks off -
            // see useAutoConnectSteamCookies's doc comment) into the same skeleton branch as the
            // cache-read init - an account with already-valid cookies never flashes the connect panel
            // first. `isManualRefreshing` (not the broader `isFetching`, which also covers the first
            // connect above) replaces the grid with the skeleton again on an explicit refresh-button
            // click - real, visible feedback that the click did something, matching GamesPage's
            // identical `isManualRefreshing` pattern instead of refreshing silently in place.
            <InventorySkeleton />
          ) : !canAccessInventory ? (
            <InventoryConnectPanel
              errorCode={errorCode}
              isConnecting={isFetching}
              onConnect={connect}
              onOpenSettings={() => openSettings('inventoryManager')}
            />
          ) : (
            <>
              <TabPanel className='flex min-h-0 flex-1 flex-col p-0' id='items'>
                {items.length === 0 && !errorCode ? (
                  <PageBannerArea hasToolbar>
                    <InventoryEmptyBanner />
                  </PageBannerArea>
                ) : (
                  <div className='flex min-h-0 flex-1'>
                    <InventoryFilterPanel
                      filterValues={filterValues}
                      isDisabled={items.length === 0}
                      searchQuery={searchQuery}
                      sortStyle={sortStyle}
                      onFilterValuesChange={setFilterValues}
                      onSearchQueryChange={setSearchQuery}
                      onSortStyleChange={style => setSortPreference('inventory', style)}
                    />
                    {/* `overflow-hidden`, not `-auto` - InventoryItemGrid is virtualized (react-window's Grid
              owns its own scroll container), matching GamesPage's identical wrapper for GamesList. */}
                    <div className='min-h-0 flex-1 overflow-hidden'>
                      <InventoryItemGrid
                        currency={currency}
                        isBusy={isBusy}
                        isFetchingPriceFor={marketHashName => pricePendingIds.has(marketHashName)}
                        isListing={isListing}
                        isLocked={isLocked}
                        isSelected={id => selectedIds.has(id)}
                        items={sortedItems}
                        priceValueFor={id => priceDrafts[id] ?? 0}
                        onListSingle={handleListSingle}
                        onOpenPriceModal={handleOpenPriceModal}
                        onPriceChange={setPriceDraft}
                        onToggleLock={toggleLock}
                        onToggleSelect={toggleSelect}
                      />
                    </div>
                  </div>
                )}
              </TabPanel>

              <GameListTabPanel id='badges'>
                <InventoryBadgesTab
                  badges={badgeCrafting.badges}
                  craftProgress={badgeCrafting.craftProgress}
                  failedAppIds={badgeCrafting.failedAppIds}
                  hasScanned={badgeCrafting.hasScanned}
                  isBusy={isBusy}
                  isCancelling={badgeCrafting.isCancelling}
                  isCrafting={badgeCrafting.isCrafting}
                  isScanning={badgeCrafting.isScanning}
                  lastRun={badgeCrafting.lastRun}
                  scanProgress={badgeCrafting.scanProgress}
                  onCancel={badgeCrafting.cancel}
                  onCraft={setCraftTarget}
                  onDismissLastRun={badgeCrafting.dismissLastRun}
                />
              </GameListTabPanel>
            </>
          )}
        </TabsRoot>

        <CraftBadgeDialog
          badge={craftTarget}
          onClose={() => setCraftTarget(null)}
          onConfirm={(badge, levels) => craft([{ appId: badge.appId, foil: badge.foil, levels }])}
        />

        <CraftAllModal
          badges={badgeCrafting.badges}
          exclusions={badgeCrafting.exclusions}
          isOpen={isCraftAllOpen}
          onConfirm={handleCraftAll}
          onExcludedChange={badgeCrafting.setExcluded}
          onOpenChange={setIsCraftAllOpen}
        />

        <PriceOrderModal
          currency={currency}
          isLoading={priceModalItem ? pricePendingIds.has(priceModalItem.marketHashName) : false}
          item={priceModalItem}
          onOpenChange={open => !open && setPriceModalAssetId(null)}
          onPickPrice={handlePickPrice}
        />
      </PageBody>
    </div>
  )
}
