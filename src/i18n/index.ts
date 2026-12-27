import type { ParseKeys } from 'i18next'
import { initReactI18next } from 'react-i18next'
import enUS from './locales/en-US.json'
import i18n from 'i18next'

export const ns = ['translation'] as const
export const defaultNS = 'translation' as const

const resources = {
  'en-US': { translation: enUS },
}

if (!i18n.isInitialized) {
  i18n.use(initReactI18next).init({
    resources,
    lng: 'en-US',
    fallbackLng: 'en-US',
    supportedLngs: ['en-US'],
    load: 'currentOnly',
    ns,
    defaultNS,
    debug: false,
    interpolation: {
      escapeValue: false,
    },
    returnNull: false,
  })
} else if (process.env.NODE_ENV === 'development') {
  i18n.addResourceBundle('en-US', defaultNS, enUS, true, true)
  i18n.emit('languageChanged', i18n.language)
}

export default i18n

declare module 'i18next' {
  interface CustomTypeOptions {
    defaultNS: typeof defaultNS
    returnNull: false
    resources: (typeof resources)['en-US']
  }
}

export type TranslationKey = ParseKeys
