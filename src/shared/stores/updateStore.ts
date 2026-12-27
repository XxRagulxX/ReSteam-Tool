import { create } from 'zustand'

interface UpdateStore {
  showChangelog: boolean
  setShowChangelog: (value: boolean) => void
}

export const useUpdateStore = create<UpdateStore>(set => ({
  showChangelog: false,
  setShowChangelog: value => set({ showChangelog: value }),
}))
