import { useTranslation } from 'react-i18next'
import { FaDiscord } from 'react-icons/fa6'
import {
  TbBookFilled,
  TbBugFilled,
  TbBulbFilled,
  TbListCheck,
  TbSquareRoundedChevronDown,
} from 'react-icons/tb'
import { Dropdown } from '@heroui/react'
import { AppTooltip } from '@/shared/components/AppTooltip'
import { useUpdateStore } from '@/shared/stores/updateStore'
import { DISCORD_URL, openExternalLink } from '@/shared/utils/links'

const GITHUB_ISSUE_URL =
  'https://github.com/zevnda/steam-game-idler/issues/new?assignees=zevnda&labels='

type MenuAction = 'guide' | 'report' | 'feature' | 'discord' | 'changelog'

export const Menu = () => {
  const { t } = useTranslation()
  const setShowChangelog = useUpdateStore(state => state.setShowChangelog)

  const handleAction = (key: MenuAction) => {
    switch (key) {
      case 'guide':
        openExternalLink('https://steamgameidler.com/docs/')
        break
      case 'report':
        openExternalLink(
          `${GITHUB_ISSUE_URL}bug%2Cinvestigating&projects=&template=issue_report.yml`,
        )
        break
      case 'feature':
        openExternalLink(
          `${GITHUB_ISSUE_URL}feature+request&projects=&template=feature_request.yml`,
        )
        break
      case 'discord':
        openExternalLink(DISCORD_URL)
        break
      case 'changelog':
        setShowChangelog(true)
        break
    }
  }

  return (
    <Dropdown.Root>
      <AppTooltip.Root delay={300}>
        <AppTooltip.Trigger>
          <Dropdown.Trigger
            aria-label={t('common.menu')}
            className='flex h-14 w-12 items-center justify-center text-foreground outline-none transition-colors hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-focus'
          >
            <TbSquareRoundedChevronDown fontSize={18} />
          </Dropdown.Trigger>
        </AppTooltip.Trigger>
        <AppTooltip.Content placement='bottom'>{t('common.menu')}</AppTooltip.Content>
      </AppTooltip.Root>

      <Dropdown.Popover placement='bottom end'>
        <Dropdown.Menu
          aria-label={t('common.menu')}
          onAction={key => handleAction(key as MenuAction)}
        >
          <Dropdown.Item id='guide' textValue={t('menu.guide')}>
            <TbBookFilled fontSize={16} />
            {t('menu.guide')}
          </Dropdown.Item>
          <Dropdown.Item id='report' textValue={t('menu.issue')}>
            <TbBugFilled fontSize={16} />
            {t('menu.issue')}
          </Dropdown.Item>
          <Dropdown.Item id='feature' textValue={t('menu.feature')}>
            <TbBulbFilled fontSize={16} />
            {t('menu.feature')}
          </Dropdown.Item>
          <Dropdown.Item id='discord' textValue={t('menu.joinDiscord')}>
            <FaDiscord fontSize={16} />
            {t('menu.joinDiscord')}
          </Dropdown.Item>
          <Dropdown.Item id='changelog' textValue={t('menu.changelog')}>
            <TbListCheck fontSize={16} />
            {t('menu.changelog')}
          </Dropdown.Item>
        </Dropdown.Menu>
      </Dropdown.Popover>
    </Dropdown.Root>
  )
}
