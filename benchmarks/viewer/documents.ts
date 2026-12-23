/** The PDFs of the viewer measurements: a scenario and the library that writes it. */
export const documents = {
    s2: { scenario: 's2', writer: 'rentnerpdf' },
    s3: { scenario: 's3', writer: 'rentnerpdf' },
    s12: { scenario: 's12', writer: 'rentnerpdf' },
    // Viewers mostly show the files of other programs.
    's3-pdfmake': { scenario: 's3', writer: 'pdfmake' },
} as const

export type DocumentId = keyof typeof documents
export const documentIds = Object.keys(documents) as DocumentId[]
