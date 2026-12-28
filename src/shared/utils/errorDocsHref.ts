const ERROR_DOCS_HREFS: Record<string, string> = {}

export const errorDocsHref = (code: string) => ERROR_DOCS_HREFS[code]
