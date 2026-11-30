import type { Library, LibraryId } from './Types/adapter.ts'

export const libraries: Record<LibraryId, Library> = {
    'react-pdf': {
        id: 'react-pdf',
        packageName: '@react-pdf/renderer',
        load: async () => (await import('./react-pdf.ts')).reactPdfAdapter,
    },
    pdfmake: {
        id: 'pdfmake',
        packageName: 'pdfmake',
        load: async () => (await import('./pdfmake.ts')).pdfmakeAdapter,
    },
}

export const libraryIds: readonly LibraryId[] = ['react-pdf', 'pdfmake']

export const isLibraryId = (value: string): value is LibraryId =>
    Object.hasOwn(libraries, value)
