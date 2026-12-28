import { useTranslation } from 'react-i18next'
import { Button, Typography } from '@heroui/react'
import { isAgentOnlyOs, usePlatformStore } from '@/shared/stores/platformStore'

interface SignInLandingProps {
  onSelectAgent: () => void
  onSelectLocal: () => void
  embedded?: boolean
  localDisabled?: boolean
  agentDisabled?: boolean
  agentDisabledReason?: string
}

const SignInLanding = ({
  onSelectAgent,
  onSelectLocal,
  embedded = false,
  localDisabled = false,
  agentDisabled = false,
  agentDisabledReason,
}: SignInLandingProps) => {
  const { t } = useTranslation()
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
        {embedded ? null : (
          <p className='text-[15px] leading-relaxed text-muted'>{t('auth.landing.subtitle')}</p>
        )}
      </div>
      {buttons}
    </div>
  )
}

export default SignInLanding
