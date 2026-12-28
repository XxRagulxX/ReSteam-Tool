import type { InventoryItem, PriceData } from '../types'
import { useCallback, useMemo, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { toast } from '@heroui/react'

// Manual "fetch price" clicks only - bulk flows (sellCandidates) call fetchItemPrice directly and
// are already spaced out server-side via settings.sellDelay, so this doesn't gate them. Mirrors
// `main`'s PriceData.tsx cooldown, which had the same scope.
const PRICE_FETCH_COOLDOWN_MS = 5_000

interface Params {
  items: InventoryItem[]
  fetchItemPrice: (item: InventoryItem, opts?: { silent?: boolean }) => Promise<PriceData | null>
}

export function useInventorySelection({ items, fetchItemPrice }: Params) {
  const { t } = useTranslation()
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set())
  const [priceDrafts, setPriceDrafts] = useState<Record<string, number>>({})
  const [priceModalAssetId, setPriceModalAssetId] = useState<string | null>(null)
  // Client-side rate-limit guard for the manual "fetch price" button - a plain ref (not state; a
  // cooldown tick shouldn't cause a re-render), read/written only inside handleOpenPriceModal.
  const priceFetchCooldownUntilRef = useRef(0)

  const selectedCount = useMemo(
    () => Array.from(selectedIds).filter(id => (priceDrafts[id] ?? 0) > 0).length,
    [selectedIds, priceDrafts],
  )

  const priceModalItem = priceModalAssetId
    ? (items.find(item => item.assetid === priceModalAssetId) ?? null)
    : null

  const toggleSelect = useCallback((assetid: string) => {
    setSelectedIds(prev => {
      const next = new Set(prev)
      if (next.has(assetid)) {
        next.delete(assetid)
      } else {
        next.add(assetid)
      }
      return next
    })
  }, [])

  const setPriceDraft = useCallback((assetid: string, value: number) => {
    setPriceDrafts(prev => ({ ...prev, [assetid]: value }))
    setSelectedIds(prev => {
      const next = new Set(prev)
      if (value > 0) {
        next.add(assetid)
      } else {
        next.delete(assetid)
      }
      return next
    })
  }, [])

  // A cached price skips the cooldown entirely (just opens the modal on already-fetched data) -
  // mirrors `main`'s PriceData.tsx handleFetchPrice, including not opening the modal at all while
  // on cooldown (nothing to show yet, and opening-then-immediately-closing on the next real fetch
  // reads as a glitch).
  const handleOpenPriceModal = useCallback(
    (item: InventoryItem) => {
      if (item.priceData) {
        setPriceModalAssetId(item.assetid)
        return
      }
      const now = Date.now()
      if (now < priceFetchCooldownUntilRef.current) {
        const secondsLeft = Math.ceil((priceFetchCooldownUntilRef.current - now) / 1000)
        toast.warning(
          t('dashboard.inventoryManager.toasts.priceFetchCooldown', { seconds: secondsLeft }),
        )
        return
      }
      priceFetchCooldownUntilRef.current = now + PRICE_FETCH_COOLDOWN_MS
      setPriceModalAssetId(item.assetid)
      fetchItemPrice(item)
    },
    [fetchItemPrice, t],
  )

  const handlePickPrice = useCallback(
    (price: number) => {
      if (priceModalAssetId) setPriceDraft(priceModalAssetId, price)
    },
    [priceModalAssetId, setPriceDraft],
  )

  const clearSelection = useCallback(() => {
    setPriceDrafts({})
    setSelectedIds(new Set())
  }, [])

  const removeFromSelection = useCallback((ids: string[]) => {
    setPriceDrafts(prev => {
      const next = { ...prev }
      for (const id of ids) delete next[id]
      return next
    })
    setSelectedIds(prev => {
      const next = new Set(prev)
      for (const id of ids) next.delete(id)
      return next
    })
  }, [])

  return {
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
  }
}
