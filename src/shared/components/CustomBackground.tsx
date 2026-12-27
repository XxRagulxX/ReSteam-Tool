import { useEffect } from 'react'
import { ThemeAmbient } from './ThemeAmbient'
import { useActiveThemeStore } from '@/shared/stores/activeThemeStore'
import { useCustomBackgroundStore } from '@/shared/stores/customBackgroundStore'
import { isSignatureTheme } from '@/shared/theme/ambientShaders'
import { invoke } from '@/shared/utils/invoke'

export const CustomBackground = () => {
  const dataUrl = useCustomBackgroundStore(state => state.dataUrl)
  const setDataUrl = useCustomBackgroundStore(state => state.setDataUrl)
  const activeTheme = useActiveThemeStore(state => state.preset)

  useEffect(() => {
    invoke<string | null>('get_custom_background_data_url')
      .then(setDataUrl)
      .catch(error => {
        console.error('Error in (get_custom_background_data_url):', error)
      })
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  const showImage = !isSignatureTheme(activeTheme) && !!dataUrl

  return (
    <div className='pointer-events-none fixed inset-0 -z-10'>
      <div className='absolute inset-0 bg-background' />
      {!showImage && <ThemeAmbient />}
      {showImage && (
        <>
          <div
            className='page-backdrop absolute inset-0 bg-cover bg-center'
            style={{
              backgroundImage: `url(${dataUrl})`,
              WebkitMaskImage: 'linear-gradient(to bottom, black 60%, transparent 100%)',
            }}
          />
          <div className='absolute inset-0 bg-background/80 backdrop-blur-xs' />
        </>
      )}
    </div>
  )
}
