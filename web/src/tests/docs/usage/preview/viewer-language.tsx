/** @jsxImportSource react */
// Snippets of docs/usage.md: the language and the texts of the viewer.
// #region viewer-german
import PdfViewer, { viewerGerman, type PdfSource } from '@rentnerkev/pdf/viewer'

export function DocumentViewer({
    source,
    locale,
}: {
    source: PdfSource
    locale: 'en' | 'de'
}) {
    return (
        <PdfViewer
            source={source}
            language={locale === 'de' ? viewerGerman : undefined}
            className="h-full w-full"
        />
    )
}
// #endregion viewer-german

// #region viewer-texts
import type { PdfViewerLanguage } from '@rentnerkev/pdf/viewer'

/** German, with a text and the name of a unit of your own. */
export const ownGerman: PdfViewerLanguage = {
    ...viewerGerman,
    downloadButton: 'Als PDF speichern',
    units: { ...viewerGerman.units, HUR: 'Std.' },
}

/** English, with one text of your own. */
export const ownEnglish: PdfViewerLanguage = { title: 'Contract' }

/** A language of your own. Its other texts stay English. */
export const french: PdfViewerLanguage = {
    locale: 'fr',
    nextPageButton: 'Page suivante',
    // The count is 0 while the PDF opens.
    pageCount: (count) => `sur ${count || '–'}`,
    units: { HUR: { one: 'heure', other: 'heures' } },
}
// #endregion viewer-texts
