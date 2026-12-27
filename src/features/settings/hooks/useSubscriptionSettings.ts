import { useState } from 'react'

// All features are free — license key management is a no-op.
export function useSubscriptionSettings() {
  const [inputKey, setInputKey] = useState('')
  const [isActivating] = useState(false)
  const [isTransferring] = useState(false)
  const [storedKey] = useState<string | null>(null)

  const activate = async () => {}
  const confirmTransfer = async () => {}
  const cancelTransfer = () => {}
  const clear = () => {}
  const copyLicenseKey = async () => {}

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
