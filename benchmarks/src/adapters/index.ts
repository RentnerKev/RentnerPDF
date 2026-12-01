import {
    localBuild,
    localInstallSize,
    missingBuildMessage,
} from '../lib/local-build.ts'
import type { ScenarioId } from '../scenarios/Types/scenario.ts'
import type { Library, LibraryId } from './Types/adapter.ts'

/** S14 compares RentnerPDF's authoring paths on S2, S4 and S12 only. */
const authoringOnly: Partial<Record<ScenarioId, string>> = {
    s1: 'S14 authoring path; runs S2, S4 and S12',
    s3: 'S14 authoring path; runs S2, S4 and S12',
    s5: 'S14 authoring path; runs S2, S4 and S12',
}

export const libraries: Record<LibraryId, Library> = {
    'react-pdf': {
        id: 'react-pdf',
        packageName: '@react-pdf/renderer',
        load: async () => (await import('./react-pdf.ts')).reactPdfAdapter,
        unsupported: {
            s12: 'no running totals; carried-forward rows would need custom pagination',
        },
    },
    pdfmake: {
        id: 'pdfmake',
        packageName: 'pdfmake',
        load: async () => (await import('./pdfmake.ts')).pdfmakeAdapter,
        unsupported: {
            s12: 'no running totals; carried-forward rows would need custom pagination',
        },
    },
    rentnerpdf: {
        id: 'rentnerpdf',
        packageName: '@rentnerkev/pdf',
        load: async () => (await import('./rentnerpdf.ts')).rentnerPdfAdapter,
        unavailable: () => (localBuild() ? undefined : missingBuildMessage),
        installSize: localInstallSize,
        heapProbe: true,
    },
    'rentnerpdf-factories': {
        id: 'rentnerpdf-factories',
        packageName: '@rentnerkev/pdf',
        load: async () =>
            (await import('./rentnerpdf-factories.ts'))
                .rentnerPdfFactoriesAdapter,
        unsupported: authoringOnly,
        unavailable: () => (localBuild() ? undefined : missingBuildMessage),
        installSize: localInstallSize,
        heapProbe: true,
    },
    'rentnerpdf-react': {
        id: 'rentnerpdf-react',
        packageName: '@rentnerkev/pdf',
        load: async () =>
            (await import('./rentnerpdf-react.ts')).rentnerPdfReactAdapter,
        unsupported: authoringOnly,
        unavailable: () =>
            localBuild()?.react === undefined ? missingBuildMessage : undefined,
        installSize: localInstallSize,
        heapProbe: true,
    },
}

export const libraryIds: readonly LibraryId[] = [
    'react-pdf',
    'pdfmake',
    'rentnerpdf',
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
