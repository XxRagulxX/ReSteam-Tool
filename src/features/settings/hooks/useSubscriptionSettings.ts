import { writeText } from '@tauri-apps/plugin-clipboard-manager'
import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { toast } from '@heroui/react'
import { logFrontendWarn } from '@/shared/utils/frontendLogging'

// All features are free — license key management is a no-op.
export function useSubscriptionSettings() {
  const { t } = useTranslation()
  const [inputKey, setInputKey] = useState('')
  const [isActivating] = useState(false)
  const [isTransferring] = useState(false)
  const [storedKey] = useState<string | null>(null)

  const activate = async () => {}
  const confirmTransfer = async () => {}
  const cancelTransfer = () => {}
  const clear = () => {}

  const copyLicenseKey = async () => {
    if (!storedKey) return
    try {
      await writeText(storedKey)
      toast.success(t('dashboard.settings.subscription.licenseKey.copied'))
    } catch (error) {
      logFrontendWarn('useSubscriptionSettings', 'license key copy failed', {
        error: String(error),
      })
      toast.danger(t('common.copyFailed'))
    }
  }

  return {
    storedKey,
    inputKey,
    setInputKey,
    isActivating,
    isTransferring,
    showTransferConfirm: false,
    activate,
    confirmTransfer,
    cancelTransfer,
    clear,
    copyLicenseKey,
  }
}
