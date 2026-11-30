import { pathToFileURL } from 'node:url'
import type {
    DocumentProps,
    PageProps,
    TextProps,
} from '../../../web/src/components/Types/props.ts'
import type {
    Component,
    PdfElement,
    PdfNode,
} from '../../../web/src/jsx/Types/element.ts'
import { localBuild, missingBuildMessage } from '../lib/local-build.ts'
import type { Adapter } from './Types/adapter.ts'

/** The part of the `@rentnerkev/pdf` API the harness uses. */
interface RentnerPdf {
    createEngine(options: {
        fonts: readonly Uint8Array[]
        defaultFont?: boolean
    }): Promise<{
        render(element: PdfElement): Promise<Uint8Array>
    }>
    Document: Component<DocumentProps<PdfNode>>
    Page: Component<PageProps<PdfNode>>
    Text: Component<TextProps<PdfNode>>
}

/** `@rentnerkev/pdf/jsx-runtime`: what the JSX transform compiles to. */
interface JsxRuntime {
    jsx<P extends object>(type: Component<P>, props: NoInfer<P>): PdfElement
}

const load = async (): Promise<{ pdf: RentnerPdf; runtime: JsxRuntime }> => {
    const build = localBuild()
    if (!build) throw new Error(missingBuildMessage)
    // The documented development override of the native loader.
    process.env.RENTNERPDF_NATIVE_LIBRARY_PATH ??= build.native
    const [pdf, runtime] = await Promise.all([
        import(pathToFileURL(build.entry).href),
        import(pathToFileURL(build.jsxRuntime).href),
    ])
    return { pdf: pdf as RentnerPdf, runtime: runtime as JsxRuntime }
}

// Idiomatic RentnerPDF: a JSX component with Tailwind classes. The harness
// runs `.ts` without a JSX transform, so it calls the automatic runtime's
// `jsx()` directly, which is what the JSX below compiles to (as the React-PDF
// adapter uses `createElement`):
//
//     <Document title="Hello world">
//         <Page size="A4" className="pt-14 px-19 pb-[64pt]">
//             <Text className="text-base">{text}</Text>
//         </Page>
//     </Document>
//
// The page padding matches the other adapters' 42/57/64 pt margins:
// pt-14 = 14 × 0.25 rem = 42 pt, px-19 = 57 pt; text-base is 12 pt.
const helloComponent = (
    { Document, Page, Text }: RentnerPdf,
    { jsx }: JsxRuntime,
): Component<{ text: string }> =>
    function Hello({ text }) {
        return jsx(Document, {
            title: 'Hello world',
            children: jsx(Page, {
                size: 'A4',
                className: 'pt-14 px-19 pb-[64pt]',
                children: jsx(Text, { className: 'text-base', children: text }),
            }),
        })
    }

export const rentnerPdfAdapter: Adapter = {
    setup: async (assets) => {
        const { pdf, runtime } = await load()
        // Same inputs as the other libraries: only the Roboto files, without
        // the bundled Noto Sans fallback family.
        const engine = await pdf.createEngine({
            fonts: [assets.fonts.regular.bytes, assets.fonts.bold.bytes],
            defaultFont: false,
        })
        const Hello = helloComponent(pdf, runtime)
        return {
            render: async (scenario) => {
                if (scenario.kind !== 'hello') {
                    throw new Error(
                        `RentnerPDF cannot render ${scenario.id} yet`,
                    )
                }
                return engine.render(
                    runtime.jsx(Hello, { text: scenario.text }),
                )
            },
        }
    },
}
