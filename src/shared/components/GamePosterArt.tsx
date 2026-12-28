import type { GameCardStyle } from '@/shared/stores/gameCardStyleStore'
import { useEffect, useState } from 'react'
import { cn } from '@heroui/react'
import { GameArtPlaceholder } from '@/shared/components/GameArtPlaceholder'
import { requestGameArt, useGameArtStore } from '@/shared/stores/gameArtStore'

interface GamePosterArtProps {
  appId: number
  name: string
  knownSrc?: string
  style?: GameCardStyle
}

const CDN_BASE = 'https://cdn.cloudflare.steamstatic.com/steam/apps'

const loadedArtSrcs = new Set<string>()

const ArtImage = ({
  src,
  name,
  className,
  onError,
}: {
  src: string
  name: string
  className: string
  onError?: () => void
}) => {
  const [isLoaded, setIsLoaded] = useState(() => loadedArtSrcs.has(src))
  return (
    <img
      alt={name}
      className={cn(
        'absolute inset-0 h-full w-full',
        className,
        'transition-opacity duration-150',
        !isLoaded && 'opacity-0',
      )}
      decoding='async'
      src={src}
      onError={onError}
      onLoad={() => {
        loadedArtSrcs.add(src)
        setIsLoaded(true)
      }}
    />
  )
}

export const GamePosterArt = ({ appId, name, knownSrc, style = 'cover' }: GamePosterArtProps) => {
  if (style === 'banner') return <BannerArt appId={appId} name={name} />
  return <CoverArt appId={appId} knownSrc={knownSrc} name={name} />
}

const BannerArt = ({ appId, name }: { appId: number; name: string }) => {
  const [isBroken, setIsBroken] = useState(false)
  if (isBroken) {
    return (
      <GameArtPlaceholder>
        <span className='relative line-clamp-2 px-3 pt-3 text-center text-sm font-semibold text-foreground/80'>
          {name}
        </span>
      </GameArtPlaceholder>
    )
  }
  return (
    <ArtImage
      className='object-cover'
      name={name}
      src={`${CDN_BASE}/${appId}/header.jpg`}
      onError={() => setIsBroken(true)}
    />
  )
}

const CoverArt = ({ appId, name, knownSrc }: Omit<GamePosterArtProps, 'style'>) => {
  const [isKnownSrcBroken, setIsKnownSrcBroken] = useState(false)
  const shouldUseKnownSrc = knownSrc !== undefined && !isKnownSrcBroken
  const resolved = useGameArtStore(state => state.resolved[appId])
  const step = useGameArtStore(state => state.fallbackSteps[appId] ?? 0)
  const advanceFallback = useGameArtStore(state => state.advanceFallback)

  useEffect(() => {
    if (!shouldUseKnownSrc) requestGameArt(appId)
  }, [appId, shouldUseKnownSrc])

  if (shouldUseKnownSrc) {
    return (
      <ArtImage
        className='object-cover'
        name={name}
        src={knownSrc}
        onError={() => setIsKnownSrcBroken(true)}
      />
    )
  }

  if (resolved === undefined) return null

  const portraits = [resolved.portrait, `${CDN_BASE}/${appId}/library_600x900.jpg`].filter(
    (url): url is string => url !== null,
  )
  const portrait = portraits[step]
  if (portrait) {
    return (
      <ArtImage
        key={portrait}
        className='object-cover'
        name={name}
        src={portrait}
        onError={() => advanceFallback(appId)}
      />
    )
  }

  if (step === portraits.length) {
    const header = `${CDN_BASE}/${appId}/header.jpg`
    return (
      <>
        <img
          alt=''
          aria-hidden
          className='absolute inset-0 h-full w-full scale-125 object-cover opacity-60 blur-xl'
          decoding='async'
          src={header}
        />
        <ArtImage
          key={header}
          className='object-contain'
          name={name}
          src={header}
          onError={() => advanceFallback(appId)}
        />
      </>
    )
  }

  return (
    <GameArtPlaceholder>
      <span className='relative line-clamp-3 px-3 pt-3 text-center text-sm font-semibold text-foreground/80'>
        {name}
      </span>
    </GameArtPlaceholder>
  )
}
