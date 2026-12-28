import type { ReactNode } from 'react'
import { memo, useState } from 'react'
import { GameArtPlaceholder } from '@/shared/components/GameArtPlaceholder'

interface GameThumbnailProps {
  appId: number
  name: string
  children?: ReactNode
}

export const GameThumbnail = memo(({ appId, name, children }: GameThumbnailProps) => {
  const [imageFailed, setImageFailed] = useState(false)

  return (
    <div className='relative aspect-460/215 overflow-hidden rounded-lg bg-surface'>
      {imageFailed ? (
        <GameArtPlaceholder />
      ) : (
        <img
          alt={`${name} header image`}
          className='absolute inset-0 h-full w-full object-cover'
          decoding='async'
          loading='lazy'
          src={`https://cdn.cloudflare.steamstatic.com/steam/apps/${appId}/header.jpg`}
          onError={() => setImageFailed(true)}
        />
      )}
      {children}
    </div>
  )
})
