import type { RecommendedSlide } from '../hooks/useRecommendedSlides'
import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import {
  TbChevronLeft,
  TbChevronRight,
  TbPlayerPlayFilled,
  TbPlayerStopFilled,
  TbTrophyFilled,
} from 'react-icons/tb'
import { Button, cn } from '@heroui/react'
import { useAchievementManagerStore } from '@/shared/stores/achievementManagerStore'
import { usePlatformStore } from '@/shared/stores/platformStore'
import { gameCardContextAttrs } from '@/shared/utils/gameCardContext'
import { revealTitleIfTruncated } from '@/shared/utils/revealTitleIfTruncated'

const AUTO_ADVANCE_MS = 7000

interface RecommendedBannerProps {
  slides: RecommendedSlide[]
  idlingAppIds: number[]
  idlePendingAppIds: Set<number>
  onToggleIdle: (appId: number) => void
}

export const RecommendedBanner = ({
  slides,
  idlingAppIds,
  idlePendingAppIds,
  onToggleIdle,
}: RecommendedBannerProps) => {
  const { t } = useTranslation()
  const openAchievementManager = useAchievementManagerStore(state => state.open)
  const forceReducedMotion = usePlatformStore(state => state.forceReducedMotion) === true
  const [activeIndex, setActiveIndex] = useState(0)
  const [isPaused, setIsPaused] = useState(false)

  const index = activeIndex % slides.length
  const current = slides[index]
  const game = current?.game ?? null
  const logo = current?.logo ?? null
  const name = game ? (game.name ?? t('dashboard.games.unknownName', { appId: game.appId })) : ''
  const isIdling = game !== null && idlingAppIds.includes(game.appId)
  const hasMultipleSlides = slides.length > 1

  const goTo = (next: number) => setActiveIndex((next + slides.length) % slides.length)

  useEffect(() => {
    if (isPaused || !hasMultipleSlides) return
    const timeout = setTimeout(
      () => setActiveIndex(previous => (previous + 1) % slides.length),
      AUTO_ADVANCE_MS,
    )
    return () => clearTimeout(timeout)
  }, [index, isPaused, hasMultipleSlides, slides.length])

  return (
    <div className='relative h-full w-full'>
      {!forceReducedMotion && (
        <div
          aria-hidden
          className='pointer-events-none absolute inset-0 scale-[1.03] opacity-40 blur-[60px] brightness-75 saturate-125'
        >
          {slides.map((slide, slideIndex) => (
            <img
              key={slide.game.appId}
              alt=''
              className={cn(
                'absolute inset-0 h-full w-full object-cover transition-opacity duration-700 ease-smooth',
                slideIndex === index ? 'opacity-100' : 'opacity-0',
              )}
              decoding='async'
              loading='eager'
              src={slide.hero}
            />
          ))}
        </div>
      )}
      <div
        className='@container relative h-full w-full overflow-hidden rounded-2xl border border-white/10 bg-surface text-white'
        onBlur={() => setIsPaused(false)}
        onFocus={() => setIsPaused(true)}
        onMouseEnter={() => setIsPaused(true)}
        onMouseLeave={() => setIsPaused(false)}
        {...(game ? gameCardContextAttrs(game.appId, name) : {})}
      >
        <div className={cn('absolute inset-0', !forceReducedMotion && 'banner-settle')}>
          {slides.map((slide, slideIndex) => (
            <img
              key={slide.game.appId}
              alt=''
              className={cn(
                'absolute inset-0 h-full w-full object-cover',
                !forceReducedMotion &&
                  'motion-safe:transition-[opacity,scale] motion-safe:duration-700 motion-safe:ease-smooth',
                slideIndex === index ? 'scale-100 opacity-100' : 'scale-[1.04] opacity-0',
              )}
              decoding='async'
              loading='eager'
              src={slide.hero}
            />
          ))}
        </div>

        <div className='pointer-events-none absolute inset-0 transition-opacity duration-700'>
          <div className='absolute inset-0 bg-linear-to-r from-black/85 via-black/35 to-transparent' />
          <div className='absolute inset-0 bg-linear-to-t from-black/60 to-transparent to-50%' />
        </div>

        <div className='pointer-events-none absolute inset-0 z-10 flex flex-col justify-between gap-4 p-6'>
          <h2 className='text-3xl font-black tracking-tight drop-shadow-md transition-opacity duration-700'>
            {t('dashboard.games.carousels.recommended')}
          </h2>

          <div className='flex items-end justify-between gap-6'>
            <div className='pointer-events-auto flex min-w-0 flex-1 flex-col gap-4'>
              {game && (
                <>
                  <div
                    className={cn(
                      'flex h-40 items-end',
                      !forceReducedMotion && 'banner-title-fade',
                    )}
                    key={game.appId}
                  >
                    {logo ? (
                      <div className='relative h-full w-full max-w-160'>
                        <img
                          alt={name}
                          className='absolute inset-0 h-full w-full object-contain object-left drop-shadow-[0_2px_12px_rgba(0,0,0,0.75)]'
                          decoding='async'
                          src={logo}
                        />
                      </div>
                    ) : (
                      <p
                        className='line-clamp-2 max-w-md text-2xl font-bold drop-shadow-md'
                        onMouseEnter={revealTitleIfTruncated}
                      >
                        {name}
                      </p>
                    )}
                  </div>

                  <div className='flex flex-wrap items-center gap-2'>
                    <Button
                      className='bg-white text-black hover:bg-white/85'
                      isPending={idlePendingAppIds.has(game.appId)}
                      onPress={() => onToggleIdle(game.appId)}
                    >
                      {isIdling ? (
                        <TbPlayerStopFilled fontSize={16} />
                      ) : (
                        <TbPlayerPlayFilled fontSize={16} />
                      )}
                      {t(
                        isIdling
                          ? 'common.gameCardMenu.stopIdling'
                          : 'common.gameCardMenu.startIdling',
                      )}
                    </Button>
                    <Button
                      isIconOnly
                      aria-label={t('common.gameCardMenu.manageAchievements')}
                      className='bg-white/15 text-white backdrop-blur-sm hover:bg-white/25'
                      onPress={() => openAchievementManager(game.appId, name)}
                    >
                      <TbTrophyFilled fontSize={16} />
                    </Button>
                  </div>
                </>
              )}
            </div>

            {hasMultipleSlides && (
              <div className='pointer-events-auto flex shrink-0 items-center gap-2'>
                <Button
                  isIconOnly
                  className='bg-white/15 text-white backdrop-blur-sm hover:bg-white/25'
                  size='sm'
                  onPress={() => goTo(index - 1)}
                >
                  <TbChevronLeft fontSize={16} />
                </Button>
                <div className='flex items-center gap-1.5 px-1'>
                  {slides.map((slide, slideIndex) => (
                    <button
                      key={slide.game.appId}
                      aria-current={slideIndex === index}
                      aria-label={slide.game.name ?? String(slide.game.appId)}
                      className={cn(
                        'h-1.5 cursor-pointer rounded-full transition-all duration-300',
                        slideIndex === index
                          ? 'w-6 bg-white'
                          : 'w-1.5 bg-white/40 hover:bg-white/70',
                      )}
                      type='button'
                      onClick={() => goTo(slideIndex)}
                    />
                  ))}
                </div>
                <Button
                  isIconOnly
                  className='bg-white/15 text-white backdrop-blur-sm hover:bg-white/25'
                  size='sm'
                  onPress={() => goTo(index + 1)}
                >
                  <TbChevronRight fontSize={16} />
                </Button>
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  )
}
