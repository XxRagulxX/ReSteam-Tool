import { Trans, useTranslation } from 'react-i18next'
import { Button, Typography } from '@heroui/react'
import { isAgentOnlyOs, usePlatformStore } from '@/shared/stores/platformStore'
import { openExternalLink } from '@/shared/utils/links'

interface SignInLandingProps {
  onSelectAgent: () => void
  onSelectLocal: () => void
  embedded?: boolean
  localDisabled?: boolean
  agentDisabled?: boolean
  agentDisabledReason?: string
}

// Entry point shown before either sign-in method - agent mode (username/password) is presented as
// the primary/recommended action (it's the new, no-local-client-needed method users should be
// steered toward), with local/CLI mode as the
// secondary fallback for users who'd rather not enter their Steam credentials into the app. On
// Linux/macOS the local/CLI button is hidden outright (not just disabled) - no local Steam client
// concept exists there at all, so agent mode is the only sign-in path; see `isAgentOnly` below. The
// full-screen two-pane shell (logo/glow, hero panel, language switch) lives one level up in
// AuthLayout, not here - this only ever renders the card itself now.
const SignInLanding = ({
  onSelectAgent,
  onSelectLocal,
  embedded = false,
  localDisabled = false,
  agentDisabled = false,
  agentDisabledReason,
}: SignInLandingProps) => {
  const { t } = useTranslation()
  // `null` (not yet checked) reads as Windows - see platformStore's own doc comment on why
  // every consumer fails open onto pre-existing Windows-only behavior rather than hiding the
  // button for one frame on every platform while the check is in flight.
  const isAgentOnly = isAgentOnlyOs(usePlatformStore(state => state.currentOs))
  const buttonClassName = 'h-12 text-[15px]'

  const buttons = (
    <div className='flex flex-col gap-3'>
      <Button
        fullWidth
        className={buttonClassName}
        isDisabled={agentDisabled}
        onPress={onSelectAgent}
      >
        {t('auth.landing.agentButton')}
      </Button>
      {agentDisabled && agentDisabledReason && (
        <Typography align='center' color='muted' type='body-xs'>
          {agentDisabledReason}
        </Typography>
      )}
      {isAgentOnly ? null : (
        <>
          <Button
            fullWidth
            className={buttonClassName}
            isDisabled={localDisabled}
            variant='secondary'
            onPress={onSelectLocal}
          >
            {t('auth.landing.localButton')}
          </Button>
          {localDisabled ? (
            <Typography align='center' color='muted' type='body-xs'>
              {t('auth.landing.localAlreadySignedIn')}
            </Typography>
          ) : null}
        </>
      )}
    </div>
  )

  return (
    <div className='flex flex-col gap-7'>
      <div className='flex flex-col gap-2.5 text-center'>
        <h2 className='text-[34px] font-bold leading-tight tracking-tight text-foreground'>
          {embedded
            ? t('dashboard.sidebar.accountSwitcher.addAccount.trigger')
            : t('auth.landing.heading')}
        </h2>
        {/* Not in AddAccountModal: "you can add more accounts later" is what it's already doing */}
        {embedded ? null : (
          <p className='text-[15px] leading-relaxed text-muted'>{t('auth.landing.subtitle')}</p>
        )}
      </div>
      {buttons}
      {/* Off in AddAccountModal: anyone adding an account has already agreed to these */}
      {embedded ? null : (
        <Typography align='center' color='muted' type='body-xs'>
          <Trans
            components={[
              <button
                key='tos'
                className='font-semibold text-accent hover:opacity-90 cursor-pointer'
                type='button'
                onClick={() => openExternalLink('https://steamgameidler.com/tos')}
              >
                Terms of Service
              </button>,
              <button
                key='privacy'
                className='font-semibold text-accent hover:opacity-90 cursor-pointer'
                type='button'
                onClick={() => openExternalLink('https://steamgameidler.com/privacy')}
              >
                Privacy Policy
              </button>,
            ]}
            i18nKey='auth.landing.acknowledge'
          />
        </Typography>
      )}
    </div>
  )
}

export default SignInLanding
