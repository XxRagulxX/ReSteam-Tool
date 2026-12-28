export function timeAgo(timestamp: number, locale: string) {
  const secondsPast = Math.floor(Date.now() / 1000 - timestamp)
  const rtf = new Intl.RelativeTimeFormat(locale, { numeric: 'always', style: 'short' })

  if (secondsPast < 60) return rtf.format(-secondsPast, 'second')
  if (secondsPast < 3600) return rtf.format(-Math.floor(secondsPast / 60), 'minute')
  if (secondsPast < 86400) return rtf.format(-Math.floor(secondsPast / 3600), 'hour')
  if (secondsPast < 2592000) return rtf.format(-Math.floor(secondsPast / 86400), 'day')
  if (secondsPast < 31536000) return rtf.format(-Math.floor(secondsPast / 2592000), 'month')
  return rtf.format(-Math.floor(secondsPast / 31536000), 'year')
}
