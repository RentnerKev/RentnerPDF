import type { PdfViewerLanguage, ViewerText } from './Types/viewer-language.ts'

/**
 * The texts of a viewer in its language. Every call brings the English text
 * along, so that an application without another language loads no table of
 * texts, and a text that a language lacks is there.
 */
export function viewerText(language: PdfViewerLanguage = {}): ViewerText {
    const text = (
        key: keyof PdfViewerLanguage,
        english: string,
        ...values: never[]
    ) => {
        const own = language[key] as
            string | ((...values: never[]) => string) | undefined
        return typeof own === 'function' ? own(...values) : (own ?? english)
    }
    text.language = language
    text.locale = language.locale ?? 'en'
    return text as ViewerText
}
