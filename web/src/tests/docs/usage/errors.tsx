// Snippets of docs/usage.md: errors, warnings, strict mode and wrap
// diagnostics.
import { Document, Keep, Page, Text, View } from '@rentnerkev/pdf'

// #region errors
import { render, RentnerPdfError } from '@rentnerkev/pdf'

function describeError(error: unknown): string {
    if (!(error instanceof RentnerPdfError)) return String(error)
    // error.code: 'INVALID_DOCUMENT', 'UNSUPPORTED_IMAGE', 'LIMIT_EXCEEDED', …
    // error.path: the IR path, for example 'pages[0].children[0]'
    // error.source: where the element was written (development JSX runtime)
    // error.componentStack: the components that were rendering
    return [`${error.code}: ${error.message}`, error.componentStack]
        .filter(Boolean)
        .join('\n')
}

let report = ''
try {
    // Text belongs inside <Text>, not directly inside a <View>.
    await render(
        <Document>
            <Page>
                <View>Loose text</View>
            </Page>
        </Document>,
    )
} catch (error) {
    report = describeError(error)
}
// #endregion errors

// #region warnings
import { createEngine } from '@rentnerkev/pdf'

const engine = await createEngine()
const typo = (
    <Document>
        <Page className="p-page">
            <Text className="pading-4 hover:underline">Hello</Text>
        </Page>
    </Document>
)
const { warnings } = await engine.renderDetailed(typo)
// [{ code: 'UNKNOWN_CLASS', className: 'pading-4', suggestion: 'p-4', path, source, … },
//  { code: 'IGNORED_VARIANT', className: 'hover:underline', path, source, … }]
// #endregion warnings

// #region on-warning
const log: string[] = []
const logging = await createEngine({
    onWarning: ({ code, message, path }) => {
        log.push(`${code}: ${message} (${path})`)
    },
})
await logging.render(typo)
// #endregion on-warning

// #region strict
const strict = await createEngine({ strict: true })
let strictCode = ''
let strictWarning = ''
try {
    await strict.render(typo)
} catch (error) {
    // UNSUPPORTED_CLASS for 'pading-4'; IGNORED_VARIANT stays a warning
    if (error instanceof RentnerPdfError) {
        strictCode = error.code
        strictWarning = error.warning ?? '' // 'UNKNOWN_CLASS', the warning it was
    }
}
// #endregion strict

// #region diagnostics
const { diagnostics } = await engine.renderDetailed(
    <Document>
        <Page size="A5" className="p-page">
            <View className="h-[150mm]" />
            <Keep>
                <Text role="h2">Payment terms</Text>
                <Text>
                    {'Payable within 14 days without deduction. '.repeat(6)}
                </Text>
            </Keep>
        </Page>
    </Document>,
)
// [{ pageIndex: 0, reason: 'KEEP_TOGETHER', path: 'pages[0].children[1]',
//    message: '…', source: { fileName, lineNumber, columnNumber } }]
// #endregion diagnostics

// #region debug-layout
const framed = await render(
    <Document>
        <Page className="p-page">
            <View className="mb-4 border p-4">
                <Text>Why is this text here?</Text>
            </View>
        </Page>
    </Document>,
    { debugLayout: true },
)
// #endregion debug-layout

// #region debug-layout-engine
import { configurePdf } from '@rentnerkev/pdf'

configurePdf({ debugLayout: process.env.PDF_LAYOUT === '1' })
// #endregion debug-layout-engine

export { diagnostics, framed, log, report, strictCode, strictWarning, warnings }
