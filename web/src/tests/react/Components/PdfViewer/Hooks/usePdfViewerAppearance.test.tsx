/** @jsxImportSource react */
import { expect, test } from 'bun:test'
import { renderToStaticMarkup } from 'react-dom/server'
import {
    type PdfViewerLanguage,
    PdfViewerProvider,
    viewerGerman,
} from '../../../../../react.ts'
import { usePdfViewerAppearance } from '../../../../../react/Components/PdfViewer/Hooks/usePdfViewerAppearance.ts'

/** The language of a viewer inside of providers with other ones. */
function languageIn(
    providers: readonly PdfViewerLanguage[],
    language?: PdfViewerLanguage,
): PdfViewerLanguage | undefined {
    let result: PdfViewerLanguage | undefined
    function Viewer() {
        result = usePdfViewerAppearance({ language }).language
        return null
    }
    renderToStaticMarkup(
        providers.reduceRight(
            (children, outer) => (
                <PdfViewerProvider language={outer}>
                    {children}
                </PdfViewerProvider>
            ),
            <Viewer />,
        ),
    )
    return result
}

test('replaces single names of a table and keeps its other ones', () => {
    const language = languageIn([viewerGerman], {
        units: { HUR: 'Std.', DAY: undefined!, XPX: { other: 'Paletten' } },
        documentTypes: { 380: 'Beleg' },
        taxCategories: undefined,
        uncheckedParts: { 'newer-elements': 'Neuere Elemente' },
        title: undefined,
    })
    expect(language).toEqual({
        ...viewerGerman,
        units: {
            ...viewerGerman.units,
            HUR: 'Std.',
            XPX: { other: 'Paletten' },
        },
        documentTypes: { ...viewerGerman.documentTypes, 380: 'Beleg' },
        uncheckedParts: {
            ...viewerGerman.uncheckedParts,
            'newer-elements': 'Neuere Elemente',
        },
    })
    // The texts of the package stay as they are.
    expect(viewerGerman.units['HUR']).toEqual({
        one: 'Stunde',
        other: 'Stunden',
    })
})

test('replaces the plural forms of a unit together', () => {
    const units = languageIn([viewerGerman, { units: { HUR: 'Std.' } }], {
        units: { HUR: { other: 'h' }, DAY: 'T' },
    })?.units
    expect(units?.['HUR']).toEqual({ other: 'h' })
    expect(units?.['DAY']).toBe('T')
    expect(units?.['H87']).toBe('Stück')
})

test('a language with a locale takes no names of the one around it', () => {
    const french = { locale: 'fr', units: { HUR: 'heure' } }
    expect(languageIn([viewerGerman], french)).toBe(french)
    // One that is no language tag makes it no part of another language.
    const invalid = { locale: '', title: 'Facture' }
    expect(languageIn([viewerGerman], invalid)).toBe(invalid)
    const own = languageIn([viewerGerman], {
        locale: undefined!,
        title: 'Beleg',
    })
    expect(own).toEqual({ ...viewerGerman, title: 'Beleg' })
})
