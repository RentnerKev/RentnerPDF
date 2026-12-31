import { describe, expect, test } from 'bun:test'
import { unitNames } from '../../../../invoice/unit-names.ts'
import { validationNote } from '../../../../invoice/xml-invoice-report.ts'
import { viewerGerman } from '../../../../react.ts'
import {
    documentTypes,
    paymentMeans,
    syntaxNames,
    taxCategories,
} from '../../../../react/Components/InvoiceView/invoice-codes.ts'
import { viewerText } from '../../../../react/Components/PdfViewer/viewer-text.ts'
import { sourceTexts, viewerSourceTexts } from './viewer-source-texts.ts'

/** The comment on each key of the texts, which holds the English text. */
async function readComments(): Promise<ReadonlyMap<string, string>> {
    const types = await Bun.file(
        new URL(
            '../../../../react/Components/PdfViewer/Types/viewer-language.types.ts',
            import.meta.url,
        ),
    ).text()
    const end = types.indexOf('/** The keys of the texts')
    expect(end).toBeGreaterThan(0)
    return new Map(
        [
            ...types
                .slice(0, end)
                .matchAll(/\/\*\*((?:(?!\*\/)[^])*)\*\/\s*readonly (\w+)\??:/g),
        ].map(([, comment, key]) => [
            key!,
            comment!.replaceAll(/\s*\n\s*\*\s?/g, ' ').trim(),
        ]),
    )
}

/** The English text in a comment, with `{}` for each value. */
function englishOf(comment: string) {
    return comment.split(';', 1)[0]!.replaceAll(/\{\w+\}/g, '{}')
}

/** Texts that the code puts together for one and for many. */
const counted = new Set([
    'exportSelectedPages',
    'invalid',
    'notFoundWithoutText',
    'otherValues',
    'pagesSelected',
    'validWithWarnings',
])

/** Entries that are no single text. */
const tables = {
    documentTypes,
    paymentMeansTypes: paymentMeans,
    syntaxes: syntaxNames,
    taxCategories,
    units: unitNames,
}
const noTexts = new Set(['locale', 'uncheckedParts', ...Object.keys(tables)])

/** What the source may say in words without a text of the language. */
const allowed = new Set([
    // Errors for the application stay in English.
    'A file embedded in the invoice is not valid Base64',
    'Could not create a PDF canvas context',
    'Could not load the PDF for printing',
    'PDF printing is unavailable',
    'The invoice file is empty',
    'usePdf() gets another document with every render: a function, Map or class instance in its props is new each time. Define it outside of your component or with useCallback() or useMemo()',
    // The value of a checkbox in the PDF, a unit, and parts of keys.
    'Yes',
    ' KiB',
    '{}Tab',
    '{}Text',
    // Half of a sentence of `otherValues`.
    'page shows',
    'pages show',
    // Attributes and styles.
    'noopener noreferrer',
    'left top',
    '{}px auto',
])
const keys =
    /^(?:(?:(?:Alt|Control|Meta|Shift)\+)?(?:\w|F3|Delete|Enter|Escape|Home|End|Tab|Arrow\w+|Page(?:Up|Down))(?: |$))+$/

/** Whether a string of the code reads like a text for people. */
function readsLikeText(text: string) {
    return (
        (/(?:^|[^\w-])[A-Z][a-z]+/.test(text) ||
            /^\W*[a-z]+(?: [a-z{}]+)+[.…]?$/.test(text)) &&
        !/^\.{1,2}\//.test(text)
    )
}

function codes(names: object) {
    return Object.keys(names).toSorted()
}
function numbers(text: string) {
    return text.match(/\d+(?:\.\d+)*/g)
}

describe('the German texts', () => {
    test('cover every text of the viewer', async () => {
        const comments = await readComments()
        expect(comments.size).toBeGreaterThan(300)
        expect(Object.keys(viewerGerman).toSorted()).toEqual(
            [...comments.keys()].toSorted(),
        )
        const empty = Object.entries(viewerGerman).filter(
            ([, text]) =>
                typeof text === 'string' && !/^\S(?:.*\S)?$/.test(text),
        )
        expect(empty).toEqual([])
    })

    test('name every code that has an English name', () => {
        for (const [key, names] of Object.entries(tables))
            expect([
                key,
                codes(viewerGerman[key as keyof typeof tables]),
            ]).toEqual([key, codes(names)])
    })

    test('name the same rules of the validation as the English one', () => {
        expect(numbers(viewerGerman.validationNote)).toEqual(
            numbers(validationNote),
        )
    })
})

/** What reads like a text in the code of a component. */
function textsIn(code: string) {
    return sourceTexts('Example.tsx', code)
        .map(({ text }) => text)
        .filter(readsLikeText)
}

describe('the English texts', () => {
    test('are the ones in the comments of the types', async () => {
        const comments = await readComments()
        const source = await viewerSourceTexts()
        const seen = new Set<string>()
        const different: unknown[] = []
        const all = new Set(source.map(({ text }) => text))
        for (const { file, key, text } of source) {
            const comment = key === undefined ? undefined : comments.get(key)
            // Lists of keys have names beside each other, too.
            if (!comment || (comments.has(text) && text !== englishOf(comment)))
                continue
            const english = englishOf(comment)
            if (text === english || counted.has(key!)) seen.add(key!)
            else if (readsLikeText(text)) different.push([file, key, text])
        }
        expect(different).toEqual([])
        const unused = [...comments].filter(
            ([key, comment]) =>
                !seen.has(key) &&
                !noTexts.has(key) &&
                // A button has its two texts apart from their keys.
                !all.has(englishOf(comment)) &&
                key !== 'validationNote',
        )
        expect(unused).toEqual([])
        expect(comments.get('validationNote')).toBe(validationNote)
    })

    test('are the only ones in the components', async () => {
        const comments = await readComments()
        const english = new Set([...comments.values()].map(englishOf))
        const fixed = (await viewerSourceTexts()).filter(
            ({ file, key, text }) =>
                // The styles and the tables of codes.
                !/(?:-styles|invoice-codes)\.ts$/.test(file) &&
                readsLikeText(text) &&
                !english.has(text) &&
                !(key && counted.has(key)) &&
                !allowed.has(text) &&
                !keys.test(text),
        )
        expect(fixed).toEqual([])
    })

    test('a fixed text in a component is found', () => {
        expect(
            textsIn(`
                // A comment with Words
                export const Example = ({ count, text }) => (
                    <p title="Some help" aria-label={\`Shows \${count} pages\`}>
                        Fixed words
                        {/['"]/.test(count) && text('page', 'Page one')}
                        {count > 1 ? 'Many of them' : \`One \${'Inner text'}\`}
                    </p>
                )
            `),
        ).toEqual([
            'Some help',
            'Shows {} pages',
            'Fixed words',
            'Page one',
            'Many of them',
            'One {}',
            'Inner text',
        ])
    })
})

describe('viewerText', () => {
    test('falls back to English for a text that a language lacks', () => {
        const text = viewerText({
            locale: 'fr',
            searchButton: 'Rechercher',
            page: (page) => `Page n° ${page}`,
            title: undefined,
        })
        expect(text('searchButton', 'Search PDF')).toBe('Rechercher')
        expect(text('page', 'Page 3', 3)).toBe('Page n° 3')
        expect(text('title', 'PDF viewer')).toBe('PDF viewer')
        expect(text('goToPage', 'Go to page 3', 3)).toBe('Go to page 3')
        expect(text.locale).toBe('fr')
    })

    test('keeps an empty text and the English formats without a locale', () => {
        const text = viewerText({ searchPartial: '' })
        expect(text('searchPartial', '(partial)')).toBe('')
        expect(text.locale).toBe('en')
        expect(text.lang).toBeUndefined()
        expect(viewerText()('title', 'PDF viewer')).toBe('PDF viewer')
    })

    test('takes the English formats for a locale that is no language tag', () => {
        for (const locale of ['', ' ', 'not a tag', 'd', 'de-', '\0']) {
            const text = viewerText({ ...viewerGerman, locale })
            expect([locale, text.lang, text.locale]).toEqual([
                locale,
                undefined,
                'en',
            ])
            expect(text('title', 'PDF viewer')).toBe('PDF-Anzeige')
        }
        for (const [locale, tag] of [
            ['de_DE', 'de-DE'],
            ['DE-ch', 'de-CH'],
            ['zh_Hant_TW', 'zh-Hant-TW'],
        ] as const) {
            const text = viewerText({ locale })
            expect(text.lang).toBe(tag)
            expect(text.locale).toBe(tag)
        }
    })
})
