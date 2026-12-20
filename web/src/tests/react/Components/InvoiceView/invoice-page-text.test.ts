import { expect, test } from 'bun:test'
import {
    foldInvoiceText,
    hasPageText,
    invoicePageText,
    pagePlace,
    placeMark,
} from '../../../../react/Components/InvoiceView/invoice-page-text.ts'
import { pageOf, runsOf } from './invoice-pages.ts'

test('joins the runs of a page into lines and cells', () => {
    const page = pageOf(0, [
        'Rechnung RE-1',
        ['Nettobetrag', '705,00 €'],
        ['Total', '838,95 €'],
    ])
    expect(page.source).toBe(
        'Rechnung RE-1\nNettobetrag\t705,00 €\nTotal\t838,95 €',
    )
    expect(page.text).toBe(
        'rechnung re-1\nnettobetrag\t705,00 €\ntotal\t838,95 €',
    )
})

test('joins the parts of a word and the words of a line as the search does', () => {
    const runs = [
        { x: 50, y: 50, width: 20, height: 10, text: 'Rech' },
        { x: 70, y: 50, width: 20, height: 10, text: 'nung' },
        { x: 95, y: 50, width: 20, height: 10, text: 'RE-1' },
    ]
    expect(invoicePageText(0, runs).source).toBe('Rechnung RE-1')
})

test('folds case, ß, dashes and the spaces of amounts', () => {
    expect(foldInvoiceText('Straße – Summe\u00a0EUR\u2009x\u3000y')).toBe(
        'strasse - summe\u202feur\u202fx y',
    )
    const offsets: number[] = []
    expect(foldInvoiceText('Maß', offsets)).toBe('mass')
    expect(offsets).toEqual([0, 1, 2, 2])
})

test('keeps a combining mark with its letter', () => {
    expect(foldInvoiceText('Fa\u0308llig')).toBe('fällig')
})

test('finds the text a place shows and the boxes of its runs', () => {
    const page = pageOf(0, [['Rechnungsbetrag', '838,95 €']])
    const start = page.text.indexOf('838')
    const place = pagePlace(page, start, start + 6)
    expect(place).toEqual({ page: 0, start, end: start + 6, shown: '838,95' })
    const mark = placeMark(page, place)
    expect(mark.text).toBe('838,95')
    expect(mark.boxes).toHaveLength(1)
    expect(mark.boxes[0]).toMatchObject({ x: 165, y: 50, width: 30 })
})

test('marks a place over several runs', () => {
    const page = pageOf(0, ['Muster IT', 'GmbH'])
    const place = pagePlace(page, 0, page.text.length)
    expect(place.shown).toBe('Muster IT GmbH')
    expect(placeMark(page, place).boxes).toHaveLength(2)
})

test('tells a page without text', () => {
    expect(hasPageText(invoicePageText(0, []))).toBe(false)
    expect(hasPageText(invoicePageText(0, runsOf([' '])))).toBe(false)
    expect(hasPageText(pageOf(0, ['Rechnung']))).toBe(true)
})
