import type {
    PdfViewerLanguage,
    ViewerText,
} from './Types/viewer-language.types.ts'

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
    let tag: string | undefined
    try {
        // Some applications write `de_DE`.
        const locale = language.locale?.replaceAll('_', '-')
        ;[tag] = Intl.getCanonicalLocales(locale)
    } catch {
        // `Intl` would refuse the tag wherever the viewer formats a value.
    }
    text.language = language
    text.lang = tag
    text.locale = tag ?? 'en'
    return text as ViewerText
}
