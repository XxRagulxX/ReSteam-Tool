import type { BootstrapPhase } from '@/shared/hooks/useSessionBootstrap'
import { lazy, Suspense, useEffect, useState } from 'react'
import { BrowserRouter, Route, Routes } from 'react-router-dom'
import { Toast } from '@heroui/react'
import SignInScreen from '@/features/agent-sign-in/components/SignInScreen'
import LocalSignInScreen from '@/features/local-sign-in/components/LocalSignInScreen'
import SignInLanding from '@/features/sign-in-landing/components/SignInLanding'
import { AuthLayout } from '@/shared/components/AuthLayout'
import { ContextMenu } from '@/shared/components/ContextMenu'
import { DashboardShell } from '@/shared/components/dashboard/DashboardShell'
import { ErrorBoundary } from '@/shared/components/ErrorBoundary'
import { FullscreenLoader } from '@/shared/components/FullscreenLoader'
import { LinuxResizeHandles } from '@/shared/components/LinuxResizeHandles'
import { Titlebar } from '@/shared/components/titlebar/Titlebar'
import { useAppReady } from '@/shared/hooks/useAppReady'
import { useContextMenu } from '@/shared/hooks/useContextMenu'
import { useGlobalErrorLogging } from '@/shared/hooks/useGlobalErrorLogging'
import { useLegacyMigrationCleanup } from '@/shared/hooks/useLegacyMigrationCleanup'
import { usePlatform } from '@/shared/hooks/usePlatform'
import { useSessionBootstrap } from '@/shared/hooks/useSessionBootstrap'
import { useTraySync } from '@/shared/hooks/useTraySync'
import { useZoomControls } from '@/shared/hooks/useZoomControls'
import { useFont } from '@/shared/theme/useFont'
import { useTheme } from '@/shared/theme/useTheme'

const GamesPage = lazy(() =>
  import('@/features/games-list/components/GamesPage').then(m => ({ default: m.GamesPage })),
)
const CardFarmingPage = lazy(() =>
  import('@/features/card-farming/components/CardFarmingPage').then(m => ({
    default: m.CardFarmingPage,
  })),
)
const AutoIdlePage = lazy(() =>
  import('@/features/auto-idle/components/AutoIdlePage').then(m => ({ default: m.AutoIdlePage })),
)
const AchievementUnlockerPage = lazy(() =>
  import('@/features/achievement-unlocker/components/AchievementUnlockerPage').then(m => ({
    default: m.AchievementUnlockerPage,
  })),
)
const IdlingPage = lazy(() =>
  import('@/features/idling/components/IdlingPage').then(m => ({ default: m.IdlingPage })),
)
const InventoryManagerPage = lazy(() =>
  import('@/features/inventory-manager/components/InventoryManagerPage').then(m => ({
    default: m.InventoryManagerPage,
  })),
)
const FreeGamesPage = lazy(() =>
  import('@/features/free-games/components/FreeGamesPage').then(m => ({
    default: m.FreeGamesPage,
  })),
)
const FavoritesPage = lazy(() =>
  import('@/features/favorites/components/FavoritesPage').then(m => ({
    default: m.FavoritesPage,
  })),
)

const IndexPage = () => {
  const [signInMethod, setSignInMethod] = useState<'landing' | 'agent' | 'local'>('landing')

  return (
    <AuthLayout>
      {signInMethod === 'landing' ? (
        <SignInLanding
          onSelectAgent={() => setSignInMethod('agent')}
          onSelectLocal={() => setSignInMethod('local')}
        />
      ) : signInMethod === 'agent' ? (
        <SignInScreen onBack={() => setSignInMethod('landing')} />
      ) : (
        <LocalSignInScreen onBack={() => setSignInMethod('landing')} />
      )}
    </AuthLayout>
  )
}

interface AppContentProps {
  onBootstrapPhaseChange: (phase: BootstrapPhase) => void
}

const AppContent = ({ onBootstrapPhaseChange }: AppContentProps) => {
  useLegacyMigrationCleanup()
  usePlatform()
  const bootstrapPhase = useSessionBootstrap()
  useEffect(() => onBootstrapPhaseChange(bootstrapPhase), [bootstrapPhase, onBootstrapPhaseChange])
  useEffect(() => () => onBootstrapPhaseChange('checking'), [onBootstrapPhaseChange])
  useZoomControls()
  useTheme()
  useFont()
  useContextMenu()
  useTraySync()

  return (
    <>
      <Toast.Provider />
      <ContextMenu />
      <LinuxResizeHandles />
      <Titlebar minimal={bootstrapPhase === 'checking'} />
      {bootstrapPhase !== 'checking' && (
        <Routes>
          <Route element={<IndexPage />} path='/' />
          <Route
            element={
              <DashboardShell>
                <ErrorBoundary>
                  <Suspense>
                    <Routes>
                      <Route element={<GamesPage />} index />
                      <Route element={<CardFarmingPage />} path='card-farming' />
                      <Route element={<AutoIdlePage />} path='auto-idle' />
                      <Route element={<AchievementUnlockerPage />} path='achievement-unlocker' />
                      <Route element={<IdlingPage />} path='idling' />
                      <Route element={<InventoryManagerPage />} path='inventory-manager' />
                      <Route element={<FreeGamesPage />} path='free-games' />
                      <Route element={<FavoritesPage />} path='favorites' />
                    </Routes>
                  </Suspense>
                </ErrorBoundary>
              </DashboardShell>
            }
            path='/dashboard/*'
          />
        </Routes>
      )}
    </>
  )
}

const App = () => {
  useAppReady()
  useGlobalErrorLogging()
  const [bootstrapPhase, setBootstrapPhase] = useState<BootstrapPhase>('checking')

  return (
    <>
      <AppContent onBootstrapPhaseChange={setBootstrapPhase} />
      <FullscreenLoader visible={bootstrapPhase === 'checking'} />
    </>
  )
}

const AppWithRouter = () => (
  <BrowserRouter>
    <App />
  </BrowserRouter>
)

export default AppWithRouter
