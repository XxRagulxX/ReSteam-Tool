import type { TranslationKey } from '@/i18n'
import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { cn } from '@heroui/react'
import { usePlatformStore } from '@/shared/stores/platformStore'

const WORD_KEYS = [
  'auth.hero.idle',
  'auth.hero.farm',
  'auth.hero.unlock',
  'auth.hero.claim',
] as const satisfies readonly TranslationKey[]
const MAX_WORD_PX = 84
const WORD_EM_PER_CHAR = 0.95
const SLIDE_MS = 6000

export const SignInHero = () => {
  const { t } = useTranslation()
  const forceReducedMotion = usePlatformStore(state => state.forceReducedMotion) === true
  const [litWord, setLitWord] = useState(0)

  useEffect(() => {
    if (forceReducedMotion) return
    const interval = setInterval(() => {
      setLitWord(previous => (previous + 1) % WORD_KEYS.length)
    }, SLIDE_MS)
    return () => clearInterval(interval)
  }, [forceReducedMotion])

  const words = WORD_KEYS.map(key => t(key))
  const longestWord = Math.max(...words.map(word => word.length))
  const fontSize = `min(${MAX_WORD_PX}px, calc(100cqw / ${(longestWord * WORD_EM_PER_CHAR).toFixed(2)}))`

  return (
    <div className='relative min-w-0 flex-1 overflow-hidden'>
      <div className='pointer-events-none absolute inset-0 bg-linear-to-t from-black/80 to-transparent to-60%' />
      <div className='pointer-events-none absolute inset-x-0 top-0 h-24 bg-linear-to-b from-black/50 to-transparent' />

      <div className='@container absolute inset-x-14 bottom-16'>
        <div
          aria-hidden
          className='flex flex-col select-none font-extrabold uppercase leading-[0.92] tracking-[-0.02em] whitespace-nowrap'
          style={{ fontSize, fontFamily: 'var(--font-unbounded)' }}
        >
          {words.map((word, index) => (
            <span
              key={WORD_KEYS[index]}
              className={cn(
                'signin-word',
                index === litWord && 'signin-word--lit',
                forceReducedMotion && 'force-reduced-motion',
              )}
            >
              {word}
            </span>
          ))}
        </div>
      </div>
    </div>
  )
}
