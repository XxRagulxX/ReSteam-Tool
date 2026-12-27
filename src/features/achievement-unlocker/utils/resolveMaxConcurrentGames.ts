import { MAX_CONCURRENT_GAMES } from '../types'

export function resolveMaxConcurrentGames(multipleGamesEnabled: boolean) {
  return multipleGamesEnabled ? MAX_CONCURRENT_GAMES : 1
}
