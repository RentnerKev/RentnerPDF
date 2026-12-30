// Snippets of docs/usage.md: opening a PDF with a password.

import type { PdfViewerDocument } from '@rentnerkev/pdf/viewer/core'

declare function showMessage(text: string): void
declare function askForPassword(hint: string): Promise<string | null>

// #region password
import { openPdf } from '@rentnerkev/pdf/viewer/core'

const messages: Record<string, string> = {
    PASSWORD_REQUIRED: 'This PDF needs a password.',
    INCORRECT_PASSWORD: 'The password is wrong.',
}

export async function pageCountOf(file: File, password?: string) {
    const pdf = await openPdf(file, {
        password,
        onError: ({ code }) =>
            showMessage(messages[code] ?? 'The file cannot be opened.'),
    })
    if (!pdf) return
    const { pageCount } = pdf
    pdf.close()
    return pageCount
}
// #endregion password

// #region ask
export function openAndAsk(file: File): Promise<PdfViewerDocument | undefined> {
    return openPdf(file, {
        onPassword: (incorrect) =>
            askForPassword(incorrect ? 'Wrong. Try again:' : 'Password:'),
        onError: (error) => showMessage(error.message),
    })
}
// #endregion ask
