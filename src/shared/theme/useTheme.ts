import type { Settings } from '@/features/settings/types'
import { useEffect } from 'react'
import { applyThemePreset, THEME_STORAGE_KEY } from './applyTheme'
import { THEME_PRESETS } from './presets'
import { invoke } from '@/shared/utils/invoke'

function isGatedPreset(theme: string) {
  return theme !== 'default' && Object.hasOwn(THEME_PRESETS, theme)
}

function resolvePreset(theme: string) {
  return isGatedPreset(theme) ? theme : 'default'
}

export function useTheme() {
  useEffect(() => {
    let cancelled = false
    invoke<Settings>('get_settings')
      .then(settings => {
        if (cancelled) return
        const preset = resolvePreset(settings.theme)
        applyThemePreset(preset)
        localStorage.setItem(THEME_STORAGE_KEY, preset)
      })
      .catch(error => {
        console.error('Error in (get_settings) [useTheme]:', error)
      })
    return () => {
      cancelled = true
    }
  }, [])
}
