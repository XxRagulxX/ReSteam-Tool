import { useLocation } from 'react-router-dom'

export const useIsActiveRoute = (href: string) => {
  const { pathname } = useLocation()
  return pathname === href
}
