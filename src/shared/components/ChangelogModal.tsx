import { useTranslation } from 'react-i18next'
import { Button, Modal } from '@heroui/react'
import { ModalDragRegion } from '@/shared/components/ModalDragRegion'
import { useUpdateStore } from '@/shared/stores/updateStore'
import { openExternalLink } from '@/shared/utils/links'

const RELEASES_URL = 'https://github.com/XxRagulxX/ReSteam-Tool/releases'

export const ChangelogModal = () => {
  const { t } = useTranslation()
  const showChangelog = useUpdateStore(state => state.showChangelog)
  const setShowChangelog = useUpdateStore(state => state.setShowChangelog)

  return (
    <Modal isOpen={showChangelog} onOpenChange={open => setShowChangelog(open)}>
      <Modal.Backdrop>
        <ModalDragRegion />
        <Modal.Container size='sm'>
          <Modal.Dialog>
            <Modal.Header>
              <Modal.Heading>{t('menu.changelog')}</Modal.Heading>
              <Modal.CloseTrigger />
            </Modal.Header>
            <Modal.Body>
              <p className='text-sm text-muted'>{t('changelog.viewOnGitHub')}</p>
            </Modal.Body>
            <Modal.Footer>
              <Button variant='secondary' onPress={() => setShowChangelog(false)}>
                {t('common.actions.close')}
              </Button>
              <Button variant='primary' onPress={() => openExternalLink(RELEASES_URL)}>
                {t('menu.changelog')}
              </Button>
            </Modal.Footer>
          </Modal.Dialog>
        </Modal.Container>
      </Modal.Backdrop>
    </Modal>
  )
}
