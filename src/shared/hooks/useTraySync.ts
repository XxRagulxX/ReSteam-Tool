import { useEffect } from 'react'
import { useTranslation } from 'react-i18next'
import { invoke } from '@/shared/utils/invoke'

export function useTraySync() {
  const { t, i18n } = useTranslation()

  useEffect(() => {
    invoke('update_tray_menu', {
      show: t('tray.show'),
      recenter: t('tray.recenter'),
      quit: t('tray.quit'),
    }).catch(error => {
      console.error('Error in (update_tray_menu):', error)
    })
  }, [t, i18n.language])
}
