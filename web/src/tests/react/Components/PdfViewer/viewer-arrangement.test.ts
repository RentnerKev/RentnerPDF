import { expect, test } from 'bun:test'
import type {
    PageArrangement,
    PickedFile,
} from '../../../../react/Components/PdfViewer/Types/viewer.types.ts'
import {
    addFiles,
    arrangePages,
    describeExportError,
    exportParts,
    exportedPages,
    focusPage,
    moveFile,
    movePages,
    removeFile,
    rotatePages,
    selectPageRange,
    toggleAllPages,
    togglePage,
} from '../../../../react/Components/PdfViewer/viewer-arrangement.ts'
import { viewerText } from '../../../../react/Components/PdfViewer/viewer-text.ts'

function select(
    pages: PageArrangement,
    ...selected: number[]
): PageArrangement {
    return { ...pages, selected: new Set(selected) }
}

test('an untouched arrangement exports every page as it is', () => {
    expect(exportedPages(arrangePages(3))).toEqual([0, 1, 2])
})

test('toggling a page starts the next range there', () => {
    let pages = togglePage(arrangePages(6), 4)
    pages = selectPageRange(pages, 0, 2)
    expect(exportedPages(pages)).toEqual([2, 3, 4])
    expect(pages.active).toBe(2)
    // The range still starts at the page that was clicked.
    expect(exportedPages(selectPageRange(pages, 0, 5))).toEqual([2, 3, 4, 5])

    pages = togglePage(pages, 3)
    expect(exportedPages(pages)).toEqual([2, 4])
})

test('a range without an earlier page starts at the given one', () => {
    expect(exportedPages(selectPageRange(arrangePages(5), 1, 3))).toEqual([
        1, 2, 3,
    ])
    const focused = focusPage(arrangePages(5), 3)
    expect(focused.selected.size).toBe(0)
    expect(exportedPages(selectPageRange(focused, 0, 4))).toEqual([3, 4])
})

test('a range follows the new order of the pages', () => {
    let pages = movePages(select(arrangePages(4), 3), -1)
    expect(pages.order).toEqual([0, 1, 3, 2])
    pages = selectPageRange(focusPage(select(pages), 1), 1, 3)
    expect(exportedPages(pages)).toEqual([1, 3])
})

test('selected pages move together and stop at both ends', () => {
    const start = select(arrangePages(5), 1, 2, 4)
    const up = movePages(start, -1)
    expect(up.order).toEqual([1, 2, 0, 4, 3])
    expect(movePages(up, -1).order).toEqual([1, 2, 4, 0, 3])
    expect(movePages(movePages(up, -1), -1).order).toEqual([1, 2, 4, 0, 3])

    const down = movePages(start, 1)
    expect(down.order).toEqual([0, 3, 1, 2, 4])
    expect(movePages(down, 1).order).toEqual([0, 3, 1, 2, 4])
    expect(start.order).toEqual([0, 1, 2, 3, 4])
})

test('rotation adds up per page and leaves out a full turn', () => {
    let pages = rotatePages(select(arrangePages(3), 0, 1))
    pages = rotatePages(select(pages, 1))
    expect(exportedPages(toggleAllPages(pages))).toEqual([
        { pageIndex: 0, rotate: 90 },
        { pageIndex: 1, rotate: 180 },
        2,
    ])
    pages = rotatePages(rotatePages(select(pages, 1)))
    expect(exportedPages(pages)).toEqual([1])
})

test('selecting all pages again clears the selection', () => {
    const all = toggleAllPages(select(arrangePages(3), 1))
    expect(all.selected.size).toBe(3)
    expect(toggleAllPages(all).selected.size).toBe(0)
})

function pdf(name: string): PickedFile {
    return new File(['%PDF-'], name)
}

/** The names before and after the open document. */
function around(pages: PageArrangement) {
    const { before, after } = exportParts(pages)
    return [before, after].map((files) =>
        files.map((file) => (file as PickedFile).name),
    )
}

test('added PDFs follow the document until they are moved', () => {
    let pages = addFiles(arrangePages(2), [pdf('a.pdf'), pdf('b.pdf')])
    expect(exportParts(pages).pages).toEqual([0, 1])
    expect(around(pages)).toEqual([[], ['a.pdf', 'b.pdf']])

    const [open, a, b] = pages.files
    pages = moveFile(moveFile(pages, b!.id, -1), b!.id, -1)
    expect(around(pages)).toEqual([['b.pdf'], ['a.pdf']])
    expect(moveFile(pages, b!.id, -1)).toBe(pages)
    expect(moveFile(pages, a!.id, 1)).toBe(pages)
    expect(around(moveFile(pages, open!.id, 1))).toEqual([
        ['b.pdf', 'a.pdf'],
        [],
    ])

    // A removed file can come back, with a number of its own.
    pages = addFiles(removeFile(pages, a!.id), [pdf('a.pdf')])
    expect(around(pages)).toEqual([['b.pdf'], ['a.pdf']])
    expect(new Set(pages.files.map(({ id }) => id)).size).toBe(3)
})

test('a failed merge names its PDF', () => {
    const pages = moveFile(addFiles(arrangePages(1), [pdf('scan.pdf')]), 1, -1)
    function describe(code: string, path?: string, arranged = pages) {
        return describeExportError({ code, path }, arranged)(viewerText())
    }
    expect(describe('UNSUPPORTED_PDF', 'sources[0]')).toBe(
        'scan.pdf is damaged or encrypted and cannot be merged.',
    )
    expect(describe('UNSUPPORTED_PDF', 'sources[1]')).toBe(
        'This document is damaged or encrypted and cannot be merged.',
    )
    expect(describe('LIMIT_EXCEEDED')).toBe('The PDFs are too large to merge.')
    for (const error of [undefined, new Error('offline')])
        expect(describeExportError(error, pages)(viewerText())).toBe(
            'Could not export the pages.',
        )
    expect(describe('UNSUPPORTED_PDF', undefined, arrangePages(1))).toBe(
        'Could not export the pages.',
    )
})
