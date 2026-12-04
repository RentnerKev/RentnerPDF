import {
    localBuild,
    localInstallSize,
    missingBuildMessage,
    missingWasmBuildMessage,
} from '../lib/local-build.ts'
import { scenarioIds } from '../scenarios/index.ts'
import type { ScenarioId } from '../scenarios/Types/scenario.ts'
import type { Library, LibraryId } from './Types/adapter.ts'

/**
 * S14 compares RentnerPDF's authoring paths on S2, S4 and S12; the React
 * path also runs the S13 server (event-loop blocking of React renders).
 */
const authoringOnly = (
    runs: string,
    extra: readonly ScenarioId[] = [],
): Partial<Record<ScenarioId, string>> => {
    const reason = `S14 authoring path; runs ${runs}`
    const skipped: readonly ScenarioId[] = [
        's1',
        's3',
        's5',
        's6',
        's7',
        's8',
        's9',
        's11',
        ...extra,
    ]
    return Object.fromEntries(skipped.map((id) => [id, reason]))
}

const runningTotals =
    'no running totals; carried-forward rows would need custom pagination'

export const libraries: Record<LibraryId, Library> = {
    'react-pdf': {
        id: 'react-pdf',
        packageName: '@react-pdf/renderer',
        load: async () => (await import('./react-pdf.ts')).reactPdfAdapter,
        unsupported: {
            s6: 'color emoji uses an image source; no equivalent COLRv1 font fallback',
            s12: runningTotals,
        },
    },
    pdfmake: {
        id: 'pdfmake',
        packageName: 'pdfmake',
        load: async () => (await import('./pdfmake.ts')).pdfmakeAdapter,
        unsupported: {
            s6: 'no equivalent automatic hyphenation and COLRv1 font fallback',
            s12: runningTotals,
        },
    },
    pdfkit: {
        id: 'pdfkit',
        packageName: 'pdfkit',
        load: async () => (await import('./pdfkit.ts')).pdfkitAdapter,
        unsupported: {
            s3: 'the PDFKit adapter covers invoices, catalogs and charts',
            s4: 'the PDFKit adapter covers invoices, catalogs and charts',
            s6: 'no equivalent automatic hyphenation and COLRv1 font fallback',
            s11: 'the PDFKit adapter covers invoices, catalogs and charts',
            s12: 'the PDFKit adapter covers invoices, catalogs and charts',
        },
    },
    jspdf: {
        id: 'jspdf',
        packageName: 'jspdf',
        load: async () => (await import('./jspdf.ts')).jspdfAdapter,
        unsupported: {
            s3: 'the jsPDF adapter covers the one-page fixtures and image catalog',
            s4: 'the jsPDF adapter covers the one-page fixtures and image catalog',
            s6: 'the jsPDF adapter has no equivalent complex-script and color-emoji layout',
            s7: 'the jsPDF adapter does not include an SVG renderer',
            s11: 'the jsPDF adapter covers the one-page fixtures and image catalog',
            s12: 'the jsPDF adapter covers the one-page fixtures and image catalog',
        },
    },
    'pdf-lib': {
        id: 'pdf-lib',
        packageName: 'pdf-lib',
        requiredPackages: ['@pdf-lib/fontkit'],
        load: async () => (await import('./pdf-lib.ts')).pdfLibAdapter,
        unsupported: {
            s3: 'the pdf-lib adapter uses positioned pages and has no flowing report layout',
            s4: 'the pdf-lib adapter has no paginated table layout',
            s6: 'the pdf-lib adapter has no equivalent bidi, hyphenation and color-emoji layout',
            s11: 'the pdf-lib adapter uses positioned pages and has no flowing report layout',
            s12: 'the pdf-lib adapter has no paginated ledger with carried totals',
        },
    },
    typst: {
        id: 'typst',
        packageName: '@myriaddreamin/typst-ts-node-compiler',
        // Embedded Typst version from the binding's v0.7.0 Cargo.lock.
        referenceEngine: 'Typst 0.14.2 typesetting engine',
        load: async () => (await import('./typst.ts')).typstAdapter,
        unsupported: {
            s6: 'the pinned Typst output does not pass the Arabic text-extraction gate',
            s11: 'the Typst report has been verified at 100 pages only',
            s12: 'the Typst reference does not implement the ledger with carried totals',
        },
    },
    rentnerpdf: {
        id: 'rentnerpdf',
        packageName: '@rentnerkev/pdf',
        load: async () => (await import('./rentnerpdf.ts')).rentnerPdfAdapter,
        unavailable: () => (localBuild() ? undefined : missingBuildMessage),
        installSize: async () => localInstallSize('native'),
        heapProbe: true,
        parallelism: 'async',
    },
    'rentnerpdf-batch': {
        id: 'rentnerpdf-batch',
        packageName: '@rentnerkev/pdf',
        load: async () => (await import('./rentnerpdf.ts')).rentnerPdfAdapter,
        unsupported: Object.fromEntries(
            scenarioIds
                .filter((id) => id !== 's8')
                .map((id) => [id, 'renderMany() comparison runs S8']),
        ),
        unavailable: () => (localBuild() ? undefined : missingBuildMessage),
        installSize: async () => localInstallSize('native'),
        parallelism: 'render-many',
    },
    'rentnerpdf-wasm': {
        id: 'rentnerpdf-wasm',
        packageName: '@rentnerkev/pdf',
        load: async () =>
            (await import('./rentnerpdf.ts')).rentnerPdfWasmAdapter,
        unavailable: () => {
            const build = localBuild()
            if (build === undefined) return missingBuildMessage
            return build.wasm === undefined
                ? missingWasmBuildMessage
                : undefined
        },
        installSize: async () => localInstallSize('wasm'),
        heapProbe: true,
        // The WebAssembly engine renders on the calling thread.
        parallelism: 'workers',
    },
    'rentnerpdf-factories': {
        id: 'rentnerpdf-factories',
        packageName: '@rentnerkev/pdf',
        load: async () =>
            (await import('./rentnerpdf-factories.ts'))
                .rentnerPdfFactoriesAdapter,
        unsupported: authoringOnly('S2, S4 and S12', ['s13']),
        unavailable: () => (localBuild() ? undefined : missingBuildMessage),
        installSize: async () => localInstallSize('native'),
        heapProbe: true,
    },
    'rentnerpdf-react': {
        id: 'rentnerpdf-react',
        packageName: '@rentnerkev/pdf',
        load: async () =>
            (await import('./rentnerpdf-react.ts')).rentnerPdfReactAdapter,
        unsupported: authoringOnly('S2, S4, S12 and S13'),
        unavailable: () =>
            localBuild()?.react === undefined ? missingBuildMessage : undefined,
        installSize: async () => localInstallSize('native'),
        heapProbe: true,
    },
}

export const competitorIds: readonly LibraryId[] = [
    'react-pdf',
    'pdfmake',
    'pdfkit',
    'jspdf',
    'pdf-lib',
    'typst',
]

export const libraryIds: readonly LibraryId[] = [
    ...competitorIds,
    'rentnerpdf',
    'rentnerpdf-batch',
    'rentnerpdf-wasm',
    'rentnerpdf-factories',
    'rentnerpdf-react',
]

export const isLibraryId = (value: string): value is LibraryId =>
    Object.hasOwn(libraries, value)

/** Why `library` does not run `scenario`, or `undefined` when it does. */
export const unsupportedReason = (
    library: LibraryId,
    scenario: ScenarioId,
): string | undefined => libraries[library].unsupported?.[scenario]
