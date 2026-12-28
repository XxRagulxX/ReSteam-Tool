import type { BootstrapPhase } from '@/shared/hooks/useSessionBootstrap'
import type { ReactNode } from 'react'
import { useEffect, useState } from 'react'
import { BrowserRouter, Route, Routes } from 'react-router-dom'
import { Toast } from '@heroui/react'
import { AchievementUnlockerPage } from '@/features/achievement-unlocker/components/AchievementUnlockerPage'
import SignInScreen from '@/features/agent-sign-in/components/SignInScreen'
import { AutoIdlePage } from '@/features/auto-idle/components/AutoIdlePage'
import { CardFarmingPage } from '@/features/card-farming/components/CardFarmingPage'
import { FavoritesPage } from '@/features/favorites/components/FavoritesPage'
import { FreeGamesPage } from '@/features/free-games/components/FreeGamesPage'
import { GamesPage } from '@/features/games-list/components/GamesPage'
import { IdlingPage } from '@/features/idling/components/IdlingPage'
import { InventoryManagerPage } from '@/features/inventory-manager/components/InventoryManagerPage'
import LocalSignInScreen from '@/features/local-sign-in/components/LocalSignInScreen'
import SignInLanding from '@/features/sign-in-landing/components/SignInLanding'
import { AuthLayout } from '@/shared/components/AuthLayout'
import { ContextMenu } from '@/shared/components/ContextMenu'
import { DashboardShell } from '@/shared/components/dashboard/DashboardShell'
import { ErrorBoundary } from '@/shared/components/ErrorBoundary'
import { FullscreenLoader } from '@/shared/components/FullscreenLoader'
import { LinuxResizeHandles } from '@/shared/components/LinuxResizeHandles'
import { SplashScreen } from '@/shared/components/SplashScreen'
import { Titlebar } from '@/shared/components/titlebar/Titlebar'
import { VersionPolicyDialog } from '@/shared/components/VersionPolicyDialog'
import { useAppReady } from '@/shared/hooks/useAppReady'
import { useContextMenu } from '@/shared/hooks/useContextMenu'
import { useGlobalErrorLogging } from '@/shared/hooks/useGlobalErrorLogging'
import { useLegacyMigrationCleanup } from '@/shared/hooks/useLegacyMigrationCleanup'
import { usePlatform } from '@/shared/hooks/usePlatform'
import { useSessionBootstrap } from '@/shared/hooks/useSessionBootstrap'
import { useTraySync } from '@/shared/hooks/useTraySync'
import { useVersionPolicy } from '@/shared/hooks/useVersionPolicy'
import { useZoomControls } from '@/shared/hooks/useZoomControls'
import { useVersionPolicyStore } from '@/shared/stores/versionPolicyStore'
import { useFont } from '@/shared/theme/useFont'
import { useTheme } from '@/shared/theme/useTheme'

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

const App = () => {
  useAppReady()
  useGlobalErrorLogging()
  const versionStatus = useVersionPolicy()
  const [bootstrapPhase, setBootstrapPhase] = useState<BootstrapPhase>('checking')

  let content: ReactNode
  if (versionStatus === 'checking') {
    content = (
      <>
        <LinuxResizeHandles />
        <Titlebar minimal />
      </>
    )
  } else if (versionStatus === 'unsupported') {
    content = (
      <>
        <LinuxResizeHandles />
        <Titlebar minimal />
        <SplashScreen className='z-0'>{null}</SplashScreen>
        <VersionPolicyDialog variant='unsupported' />
      </>
    )
  } else {
    content = <AppContent onBootstrapPhaseChange={setBootstrapPhase} />
  }

  return (
    <>
      {content}
      <FullscreenLoader
        visible={
          versionStatus === 'checking' ||
          (versionStatus !== 'unsupported' && bootstrapPhase === 'checking')
        }
      />
    </>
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
  const showOutdatedPrompt = useVersionPolicyStore(
    state => state.status === 'outdated' && !state.outdatedDismissed,
  )

  return (
    <>
      <Toast.Provider />
      <ContextMenu />
      <LinuxResizeHandles />
      <Titlebar minimal={bootstrapPhase === 'checking'} />
      {showOutdatedPrompt && <VersionPolicyDialog variant='outdated' />}
      {bootstrapPhase !== 'checking' && (
        <Routes>
          <Route element={<IndexPage />} path='/' />
          <Route
            element={
              <DashboardShell>
                <ErrorBoundary>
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

const AppWithRouter = () => (
  <BrowserRouter>
    <App />
  </BrowserRouter>
)

export default AppWithRouter
