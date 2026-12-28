import { useTranslation } from 'react-i18next'
import { TbLayoutSidebar, TbLayoutSidebarFilled } from 'react-icons/tb'
import {
  VscChromeClose,
  VscChromeMaximize,
  VscChromeMinimize,
  VscChromeRestore,
} from 'react-icons/vsc'
import { useLocation } from 'react-router-dom'
import { Button, cn, Separator } from '@heroui/react'
import { Logo } from '@/shared/components/dashboard/Logo'
import { GlobalSearchBar } from '@/shared/components/search/GlobalSearchBar'
import { Notifications } from '@/shared/components/titlebar/Notifications'
import { useTitlebar } from '@/shared/hooks/useTitlebar'
import { usePlatformStore } from '@/shared/stores/platformStore'
import { useSidebarStore } from '@/shared/stores/sidebarStore'

const SHOW_TITLEBAR_SIDEBAR_TOGGLE = false

interface TitlebarProps {
  minimal?: boolean
}

export const Titlebar = ({ minimal = false }: TitlebarProps) => {
  const { t } = useTranslation()
  const { isMaximized, minimize, toggleMaximize, close } = useTitlebar()
  const { pathname } = useLocation()
  const isDashboard = pathname.startsWith('/dashboard')
  const overArt = !minimal && !isDashboard
  const collapsed = useSidebarStore(state => state.collapsed)
  const hydrated = useSidebarStore(state => state.hydrated)
  const isMac = usePlatformStore(state => state.currentOs) === 'macos'
  const toggleSidebar = useSidebarStore(state => state.toggle)

  return (
    <div
      className={cn(
        'fixed left-0 top-0 h-14 w-screen select-none',
        minimal
          ? 'z-9999 bg-transparent'
          : isDashboard
            ? 'z-50 border-b border-border bg-(--app-chrome)'
            : 'z-50',
      )}
      data-tauri-drag-region
    >
      <div className='flex h-14 w-full items-center' data-tauri-drag-region>
        {isMac && (
          <div className='h-14 w-(--traffic-lights-width) shrink-0' data-tauri-drag-region />
        )}
        {!minimal && (
          <>
            <div
              className={cn(
                'flex h-14 shrink-0 items-center',
                isDashboard && hydrated && 'transition-[width] duration-200',
                isDashboard
                  ? collapsed
                    ? 'w-16 justify-center'
                    : 'w-64 justify-start pl-4'
                  : 'justify-start pl-4',
              )}
              data-tauri-drag-region
            >
              <Logo />
              {(!isDashboard || !collapsed) && (
                <p
                  className='ml-3 truncate text-sm font-semibold text-foreground'
                  data-tauri-drag-region
                  style={{ fontFamily: 'var(--font-unbounded)' }}
                >
                  {t('common.appName')}
                </p>
              )}
            </div>
            <div className='flex h-14 shrink-0 items-center'>
              {isDashboard && SHOW_TITLEBAR_SIDEBAR_TOGGLE && (
                <Button
                  isIconOnly
                  aria-label={t('dashboard.settings.keybinds.toggleSidebar')}
                  className='h-14 w-12 rounded-none'
                  variant='ghost'
                  onPress={toggleSidebar}
                >
                  {collapsed ? (
                    <TbLayoutSidebarFilled fontSize={18} />
                  ) : (
                    <TbLayoutSidebar fontSize={18} />
                  )}
                </Button>
              )}
            </div>
          </>
        )}

        <div className='flex-1' data-tauri-drag-region />

        <div className='flex h-14 shrink-0 items-center justify-end'>
          {!minimal && (
            <>
              {isDashboard && <Notifications />}
              {!isMac && isDashboard && <Separator orientation='vertical' />}
            </>
          )}

          {!isMac && (
            <>
              <Button
                isIconOnly
                className={cn('h-14 w-12 rounded-none', overArt && 'titlebar-frosted')}
                variant='ghost'
                onPress={minimize}
              >
                <VscChromeMinimize fontSize={16} />
              </Button>
              <Button
                isIconOnly
                aria-label={isMaximized ? 'Restore' : 'Maximize'}
                className={cn('h-14 w-12 rounded-none', overArt && 'titlebar-frosted')}
                variant='ghost'
                onPress={toggleMaximize}
              >
                {isMaximized ? (
                  <VscChromeRestore fontSize={16} />
                ) : (
                  <VscChromeMaximize fontSize={16} />
                )}
              </Button>
              <Button
                isIconOnly
                className={cn(
                  'h-14 w-12 rounded-none',
                  overArt ? 'titlebar-frosted titlebar-frosted--close' : 'hover:bg-danger',
                )}
                variant='ghost'
                onPress={close}
              >
                <VscChromeClose fontSize={16} />
              </Button>
            </>
          )}
        </div>
      </div>

      {!minimal && <GlobalSearchBar />}
    </div>
  )
}
