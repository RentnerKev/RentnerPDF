import {
    localBuild,
    localInstallSize,
    missingBuildMessage,
} from '../lib/local-build.ts'
import type { ScenarioId } from '../scenarios/Types/scenario.ts'
import type { Library, LibraryId } from './Types/adapter.ts'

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
    },
}

export const libraryIds: readonly LibraryId[] = [
    'react-pdf',
    'pdfmake',
    'rentnerpdf',
]

export const isLibraryId = (value: string): value is LibraryId =>
    Object.hasOwn(libraries, value)

/** Why `library` does not run `scenario`, or `undefined` when it does. */
export const unsupportedReason = (
    library: LibraryId,
    scenario: ScenarioId,
): string | undefined => libraries[library].unsupported?.[scenario]
