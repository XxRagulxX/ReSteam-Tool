import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { AlertDialog, Button } from '@heroui/react'
import { useVersionPolicyStore } from '@/shared/stores/versionPolicyStore'
import { logFrontendInfo, logFrontendWarn } from '@/shared/utils/frontendLogging'
import { invoke } from '@/shared/utils/invoke'
import { openExternalLink } from '@/shared/utils/links'

const DOWNLOAD_URL = 'https://github.com/XxRagulxX/ReSteam-Tool/releases/latest'

interface VersionPolicyDialogProps {
  // `unsupported` is the hard block: rendered alone by the `_app.tsx` gate, not dismissible, and
  // its only exits are updating or quitting. `outdated` is the dismissible pre-warning, rendered
  // inside the normal app.
  variant: 'outdated' | 'unsupported'
}

/**
 * The update prompt for a build the remote version policy has flagged (see `useVersionPolicy`).
 * "Install update" reuses the normal in-app update flow (`performUpdate`, which swaps in
 * `UpdateLoader` and relaunches). Builds that can't self-update (portable zip, Linux deb/rpm, dev)
 * get "Download update" instead, opening the latest GitHub release - as does an in-app update check
 * that fails or finds nothing to install, so the button never dead-ends. A failed download/install
 * shows UpdateLoader's retry/continue error state instead, and "continue" returns here.
 */
export const VersionPolicyDialog = ({ variant }: VersionPolicyDialogProps) => {
  const { t } = useTranslation()
  const currentVersion = useVersionPolicyStore(state => state.currentVersion)
  const dismissOutdated = useVersionPolicyStore(state => state.dismissOutdated)
  const [isBusy, setIsBusy] = useState(false)
  const isBlocking = variant === 'unsupported'

  const handleUpdate = async () => {
    setIsBusy(true)
    logFrontendInfo('VersionPolicyDialog', 'user chose to download update', {
      variant,
      currentVersion,
    })
    await openExternalLink(DOWNLOAD_URL)
    setIsBusy(false)
  }

  const handleSecondary = () => {
    if (isBlocking) {
      logFrontendInfo('VersionPolicyDialog', 'user quit from the unsupported-version block', {
        currentVersion,
      })
      invoke('quit_app').catch(error =>
        logFrontendWarn('VersionPolicyDialog', 'quit failed', { error: String(error) }),
      )
    } else {
      logFrontendInfo('VersionPolicyDialog', 'user dismissed the outdated-version prompt', {
        currentVersion,
      })
      dismissOutdated()
    }
  }

  return (
    <AlertDialog
      isOpen
      onOpenChange={open => {
        if (!open && !isBlocking) handleSecondary()
      }}
    >
      <AlertDialog.Backdrop isDismissable={!isBlocking} isKeyboardDismissDisabled={isBlocking}>
        <AlertDialog.Container>
          <AlertDialog.Dialog>
            <AlertDialog.Header>
              <AlertDialog.Icon status={isBlocking ? 'danger' : 'warning'} />
              <AlertDialog.Heading>
                {t(isBlocking ? 'versionPolicy.unsupported.title' : 'versionPolicy.outdated.title')}
              </AlertDialog.Heading>
            </AlertDialog.Header>
            <AlertDialog.Body>
              <p>
                {t(
                  isBlocking
                    ? 'versionPolicy.unsupported.description'
                    : 'versionPolicy.outdated.description',
                )}
              </p>
              {currentVersion && (
                <p className='mt-2 text-sm text-muted'>
                  {t('versionPolicy.currentVersion', { version: currentVersion })}
                </p>
              )}
            </AlertDialog.Body>
            <AlertDialog.Footer>
              <Button variant='secondary' isDisabled={isBusy} onPress={handleSecondary}>
                {t(isBlocking ? 'tray.quit' : 'versionPolicy.remindLater')}
              </Button>
              <Button variant='primary' isPending={isBusy} onPress={handleUpdate}>
                {t('versionPolicy.downloadUpdate')}
              </Button>
            </AlertDialog.Footer>
          </AlertDialog.Dialog>
        </AlertDialog.Container>
      </AlertDialog.Backdrop>
    </AlertDialog>
  )
}
