import { useEffect } from 'react'
import { useUpdateStore } from '@/shared/stores/updateStore'

export function useCheckForUpdates() {
  const setInitialCheckSettled = useUpdateStore(state => state.setInitialCheckSettled)

  useEffect(() => {
    if (localStorage.getItem('hasUpdated')) {
      localStorage.removeItem('hasUpdated')
    }
    setInitialCheckSettled(true)
  }, [setInitialCheckSettled])
}
