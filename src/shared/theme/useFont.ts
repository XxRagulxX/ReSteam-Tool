import type { Settings } from '@/features/settings/types'
import type { FontPreset } from './font'
import { useEffect } from 'react'
import { applyFont, FONT_STORAGE_KEY } from './applyFont'
import { FONT_CSS_VARS } from './font'
import { invoke } from '@/shared/utils/invoke'

function isGatedFont(font: string) {
  return font !== 'inter' && Object.hasOwn(FONT_CSS_VARS, font)
}

function resolveFont(font: string) {
  return isGatedFont(font) ? (font as FontPreset) : null
}

export function useFont() {
  useEffect(() => {
    let cancelled = false
    invoke<Settings>('get_settings')
      .then(settings => {
        if (cancelled) return
        const font = resolveFont(settings.font)
        applyFont(font)
        localStorage.setItem(FONT_STORAGE_KEY, font ?? 'inter')
      })
      .catch(error => {
        console.error('Error in (get_settings) [useFont]:', error)
      })
    return () => {
      cancelled = true
    }
  }, [])
}
