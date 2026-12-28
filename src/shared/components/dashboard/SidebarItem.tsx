import type { ComponentType } from 'react'
import { useTranslation } from 'react-i18next'
import { NavLink, useLocation, useNavigate } from 'react-router-dom'
import { cn } from '@heroui/react'
import { AppTooltip } from '@/shared/components/AppTooltip'
import { useIsActiveRoute } from '@/shared/hooks/useIsActiveRoute'
import { navigateWithPageTransition } from '@/shared/utils/pageTransition'
import { revealTitleIfTruncated } from '@/shared/utils/revealTitleIfTruncated'

interface SidebarItemProps {
  href: string
  icon: ComponentType<{ fontSize?: number; className?: string; strokeWidth?: number }>
  label: string
  running?: boolean
  collapsed?: boolean
  iconHighlighted?: boolean
  onReselect?: () => void
}

const RunningDot = ({ className }: { className?: string }) => (
  <span aria-hidden className={cn('relative flex size-1.5 shrink-0', className)}>
    <span
      className='absolute inline-flex size-full rounded-full bg-accent opacity-60 motion-safe:animate-ping'
      style={{ animationDuration: '2s' }}
    />
    <span className='relative inline-flex size-1.5 rounded-full bg-accent' />
  </span>
)

export const SidebarItem = ({
  href,
  icon: Icon,
  label,
  running = false,
  collapsed = false,
  iconHighlighted = false,
  onReselect,
}: SidebarItemProps) => {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const { pathname } = useLocation()
  const isActive = useIsActiveRoute(href)
  const runningLabel = t('common.status.running')

  const link = (
    <NavLink
      aria-label={collapsed ? (running ? `${label}, ${runningLabel}` : label) : undefined}
      className={cn(
        'relative flex h-9 items-center gap-3 rounded-lg px-3 text-sm font-semibold outline-none transition-colors',
        'focus-visible:ring-2 focus-visible:ring-focus',
        collapsed && 'justify-center px-0',
        isActive
          ? 'bg-surface-secondary text-foreground'
          : 'text-muted hover:bg-surface-hover hover:text-foreground',
      )}
      to={href}
      onClick={event => {
        event.preventDefault()
        void navigateWithPageTransition(navigate, pathname, href, isActive ? onReselect : undefined)
      }}
    >
      <span
        aria-hidden
        className={cn(
          'absolute top-1/2 -left-2 h-4 w-0.75 -translate-y-1/2 rounded-r-full bg-accent transition-[scale,opacity] duration-200',
          isActive ? 'scale-y-100 opacity-100' : 'scale-y-50 opacity-0',
        )}
      />
      <Icon
        className={cn(
          'shrink-0 transition-colors duration-200',
          collapsed && running
            ? 'text-accent motion-safe:animate-pulse'
            : iconHighlighted
              ? 'text-[#ffc700]'
              : isActive && 'text-accent',
        )}
        fontSize={18}
        strokeWidth={1.5}
      />
      {!collapsed && (
        <>
          <span className='truncate' onMouseEnter={revealTitleIfTruncated}>
            {label}
          </span>
          {running && (
            <>
              <RunningDot className='ml-auto' />
              <span className='sr-only'>{runningLabel}</span>
            </>
          )}
        </>
      )}
    </NavLink>
  )

  if (!collapsed) return link

  return (
    <AppTooltip.Root delay={300}>
      <AppTooltip.Trigger>{link}</AppTooltip.Trigger>
      <AppTooltip.Content placement='right'>{label}</AppTooltip.Content>
    </AppTooltip.Root>
  )
}
