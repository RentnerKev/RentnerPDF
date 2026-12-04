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
        unsupported: { s12: runningTotals },
    },
    pdfmake: {
        id: 'pdfmake',
        packageName: 'pdfmake',
        load: async () => (await import('./pdfmake.ts')).pdfmakeAdapter,
        unsupported: { s12: runningTotals },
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

export const libraryIds: readonly LibraryId[] = [
    'react-pdf',
    'pdfmake',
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
