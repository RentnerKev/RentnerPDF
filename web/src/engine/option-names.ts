// The names of the options, for those that have no effect: the type checker
// misses them in JavaScript, in spread objects and in what a function returns.
import { closestName } from './closest-name.ts'
import type { OptionTaker } from './Types/option-names.types.ts'
import type { RenderWarning } from './Types/render-result.types.ts'

const PAGE_ENGINE =
    'fonts fontFallback defaultFont strict onWarning debugLayout theme rootFontSize cache limits wasmModule assetBaseUrl'
const ENGINE = `${PAGE_ENGINE} backend threads`
const CALL = 'signal onProgress onWarning'
const RENDER = `${CALL} debugLayout`

/**
 * The names as the types have them, in one string each, which takes less room
 * in a browser bundle. The type tests compare them with the types.
 */
export const optionNames = {
    'configurePdf()': `${ENGINE} browser`,
    '`browser`': PAGE_ENGINE,
    'createEngine()': ENGINE,
    'createWorkerEngine()': `${PAGE_ENGINE} worker`,
    '`cache`': 'imageBytesMax shapedRunsMax',
    'a render': `${RENDER} encryption`,
    'renderPreview()': `${RENDER} request`,
    'renderMany()': `${CALL} concurrency stopOnError encryption`,
    'exportPages()': 'pages signal encryption',
    'mergePdfs()': 'signal encryption',
    'getInvoiceFile()': 'signal',
    'renderToPdf()': `${RENDER} engine timeoutMs encryption`,
    'renderToPreview()': `${RENDER} engine timeoutMs request`,
    'pdfResponse()': 'filename download headers engine timeoutMs encryption',
    'pdfResponse(pdf)': 'filename download headers',
    'previewResponse()': 'schema headers engine timeoutMs',
    'renderXmlInvoice()': 'fileName locale engine signal limits assetBaseUrl',
    // Of an invoice that openInvoice() opened.
    'toPdf()': 'locale engine signal',
} as const

/** Names that are meant to protect a PDF, such as `userPassword` in PDFKit. */
const PROTECTION = /^encr|password|^permissions?$/i

const NONE: readonly never[] = []
const known: Partial<Record<OptionTaker, ReadonlySet<string>>> = {}

/** The names in `options` that `taker` does not know. */
export function unknownOptions(
    taker: OptionTaker,
    options: object | undefined,
): readonly string[] {
    let unknown: string[] | undefined
    for (const name in options) {
        const names = (known[taker] ??= new Set(optionNames[taker].split(' ')))
        if (names.has(name) || Reflect.get(options, name) === undefined)
            continue
        unknown ??= []
        unknown.push(name)
    }
    return unknown ?? NONE
}

function suggestionFor(taker: OptionTaker, name: string): string | undefined {
    return closestName(name, optionNames[taker].split(' '))
}

function errorHint(taker: OptionTaker, name: string): string {
    if (optionNames['a render'].split(' ').includes(name))
        return `; it belongs to a render: render(document, { ${name} })`
    const suggestion = suggestionFor(taker, name)
    if (suggestion !== undefined) return `; did you mean \`${suggestion}\`?`
    return PROTECTION.test(name)
        ? "; a PDF gets a password with { encryption: { userPassword: '…' } } in its render"
        : ''
}

/** The error for an option that `taker` refuses. */
export function optionError(taker: OptionTaker, name: string): TypeError {
    return new TypeError(
        `\`${name}\` is no option of ${taker}${errorHint(taker, name)}`,
    )
}

/**
 * The warnings for the unknown names in `options`. One that is meant to
 * protect the PDF fails, because the PDF would be open to everyone.
 */
export function optionWarnings(
    taker: OptionTaker,
    options: object | undefined,
): readonly RenderWarning[] {
    const names = unknownOptions(taker, options)
    if (names.length === 0) return NONE
    return names.map((name) => {
        if (
            PROTECTION.test(name) ||
            closestName(name, ['encryption']) !== undefined
        )
            throw optionError(taker, name)
        const suggestion = suggestionFor(taker, name)
        const code = 'UNKNOWN_OPTION'
        const message = `\`${name}\` is no option of ${taker} and has no effect`
        return suggestion === undefined
            ? { code, message }
            : { code, message, suggestion }
    })
}
