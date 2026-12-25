import type { LaunchOptions } from '@playwright/test'

/**
 * Turns on Firefox's own PDF viewer, which shows the PDF of an `<iframe>`.
 * Without it, Playwright's Firefox displays an "Open PDF" placeholder.
 *
 * Only for spec files that download no PDF: with the viewer on, Firefox opens
 * a saved PDF in it and Playwright 1.66 reports no `download` event.
 */
export const builtInPdfViewer: { launchOptions: LaunchOptions } = {
    launchOptions: { firefoxUserPrefs: { 'pdfjs.disabled': false } },
}
