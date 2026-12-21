// The page selections of the worker checks in features.ts. The Playwright
// tests pass the same selections to the native engine of the package.
import type { PageSelection } from '@rentnerkev/pdf'

/** The second page turned to the right, then the first page. */
export const exportedPages: readonly PageSelection[] = [
    { pageIndex: 1, rotate: 90 },
    0,
]

/** After the exported pages, the second page of the source again. */
export const mergedPages: readonly PageSelection[] = [1]
