import { pathToFileURL } from 'node:url'
import type { Document } from '../../../web/src/ir/ir.generated.ts'
import { localBuild, missingBuildMessage } from '../lib/local-build.ts'
import type { Adapter } from './Types/adapter.ts'

type DocumentInput = Omit<Document, 'v'>

/** The part of the `@rentnerkev/pdf` API the harness uses. */
interface RentnerPdf {
    createEngine(options: {
        fonts: readonly Uint8Array[]
        defaultFont?: boolean
    }): Promise<{
        render(document: DocumentInput): Promise<Uint8Array>
    }>
}

const load = async (): Promise<RentnerPdf> => {
    const build = localBuild()
    if (!build) throw new Error(missingBuildMessage)
    // The documented development override of the native loader.
    process.env.RENTNERPDF_NATIVE_LIBRARY_PATH ??= build.native
    return (await import(pathToFileURL(build.entry).href)) as RentnerPdf
}

// Idiomatic RentnerPDF: IR with Tailwind classes. The page padding matches the
// other adapters' 42/57/64 pt margins: pt-14 = 14 × 0.25 rem = 42 pt,
// px-19 = 57 pt; text-base is 12 pt.
const helloDocument = (text: string): DocumentInput => ({
    meta: { title: 'Hello world' },
    pages: [
        {
            size: 'A4',
            className: 'pt-14 px-19 pb-[64pt]',
            children: [{ t: 'text', className: 'text-base', text }],
        },
    ],
})

export const rentnerPdfAdapter: Adapter = {
    setup: async (assets) => {
        const { createEngine } = await load()
        // Same inputs as the other libraries: only the Roboto files, without
        // the bundled Noto Sans fallback family.
        const engine = await createEngine({
            fonts: [assets.fonts.regular.bytes, assets.fonts.bold.bytes],
            defaultFont: false,
        })
        return {
            render: async (scenario) => {
                if (scenario.kind !== 'hello') {
                    throw new Error(
                        `RentnerPDF cannot render ${scenario.id} yet`,
                    )
                }
                return engine.render(helloDocument(scenario.text))
            },
        }
    },
}
