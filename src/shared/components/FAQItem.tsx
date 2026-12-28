import type { ReactNode } from 'react'
import { useId } from 'react'
import { FaChevronDown } from 'react-icons/fa6'
import { cn } from '@heroui/react'

export function FAQItem({
  q,
  a,
  footer,
  isOpen,
  onToggle,
}: {
  q: string
  a: string
  footer?: ReactNode
  isOpen: boolean
  onToggle: () => void
}) {
  const panelId = useId()

  return (
    <div className='overflow-hidden rounded-xl bg-surface duration-150 hover:bg-surface-hover'>
      <button
        aria-controls={panelId}
        aria-expanded={isOpen}
        className='flex w-full cursor-pointer items-center justify-between gap-3 px-4 py-3 text-left outline-none focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-inset'
        type='button'
        onClick={onToggle}
      >
        <span className='text-sm font-semibold text-foreground'>{q}</span>
        <FaChevronDown
          className={cn('faq-chevron shrink-0 text-muted', isOpen && 'is-open')}
          size={12}
        />
      </button>

      <div className={cn('faq-panel', isOpen && 'is-open')} id={panelId} inert={!isOpen}>
        <div>
          <div className='whitespace-pre-line px-4 pb-4 text-sm leading-relaxed text-muted'>
            {a}
            {footer}
          </div>
        </div>
      </div>
    </div>
  )
}
