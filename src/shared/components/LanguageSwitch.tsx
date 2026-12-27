import { useTranslation } from 'react-i18next'

export const LanguageSwitch = ({ className = 'w-62.5' }: { className?: string }) => {
  const { t } = useTranslation()
  return (
    <span
      aria-label={t('dashboard.settings.general.language.label')}
      className={`flex items-center px-3 py-2 text-sm text-foreground ${className}`}
    >
      {t('dashboard.settings.general.language.english')}
    </span>
  )
}
