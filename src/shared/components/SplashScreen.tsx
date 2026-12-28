import type { ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { cn } from '@heroui/react'
import { SplashBackdrop, SplashGlow, SplashMark } from '@/shared/components/SplashScene'

interface SplashScreenProps {
  children?: ReactNode
  className?: string
}

export const SplashScreen = ({ children, className }: SplashScreenProps) => {
  const { t } = useTranslation()
  return (
    <div className={cn('fixed inset-0 z-9998 h-screen w-screen bg-black', className)}>
      <SplashBackdrop />
      <div className='absolute inset-0 z-10 flex flex-col items-center justify-center space-y-10'>
        <div className='relative flex flex-col items-center gap-6'>
          <SplashGlow />
          <SplashMark />
          <p
            className='relative text-4xl font-black uppercase text-white'
            style={{ fontFamily: 'var(--font-unbounded)' }}
          >
            {t('common.appName')}
          </p>
        </div>
        {children}
      </div>
    </div>
  )
}
