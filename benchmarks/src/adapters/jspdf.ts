import { jsPDF } from 'jspdf'
import { reportPageLabel } from '../lib/text-report.ts'
import type { InvoiceView } from '../scenarios/Types/invoice-view.types.ts'
import type { ImagesScenario } from '../scenarios/Types/scenario.types.ts'
import type { Adapter, Assets } from './Types/adapter.types.ts'

const muted = '#6b7280'
const top = { baseline: 'top' } as const
const topRight = { ...top, align: 'right' } as const

// Match the other invoice adapters' A4 margins, table and footer. jsPDF's
// text and drawing primitives position the fixed one-page layout directly.
const drawInvoice = (
    doc: jsPDF,
    view: InvoiceView,
    logo: Assets['logo'],
): void => {
    const left = 57
    const right = doc.internal.pageSize.getWidth() - left
    const width = right - left
    doc.addImage(logo.png, 'PNG', left, 42, logo.widthPt, logo.heightPt)
    doc.setFontSize(9)
    view.supplierLines.forEach((line, index) => {
        doc.setFont('Roboto', index === 0 ? 'bold' : 'normal')
        doc.text(line, right, 42 + index * 12, topRight)
    })

    doc.setFontSize(7).setTextColor(muted).text(view.senderLine, left, 106, top)
    doc.setFontSize(9).setTextColor('#000000')
    view.recipientLines.forEach((line, index) => {
        doc.text(line, left, 121 + index * 12, top)
    })
    view.meta.forEach(([label, value], index) => {
        const y = 121 + index * 14
        doc.setTextColor(muted).text(label, left + 280, y, top)
        doc.setTextColor('#000000').text(value, left + 370, y, top)
    })
    doc.setFont('Roboto', 'bold')
        .setFontSize(16)
        .text(view.title, left, 192, top)

    const rows = [view.columns.map(({ header }) => header), ...view.rows]
    const totalWeight = view.columns.reduce(
        (sum, column) => sum + column.weight,
        0,
    )
    const tableTop = 222
    const rowHeight = 16
    doc.setFontSize(9)
    rows.forEach((row, index) => {
        const y = tableTop + index * rowHeight
        if (index === 0) {
            doc.setLineWidth(1).line(left, y + rowHeight, right, y + rowHeight)
        } else if (index % 2 === 0) {
            doc.setFillColor('#f3f4f6').rect(left, y, width, rowHeight, 'F')
        }
        doc.setFont('Roboto', index === 0 ? 'bold' : 'normal')
        let x = left
        view.columns.forEach(({ align, weight }, column) => {
            const cellWidth = (width * weight) / totalWeight
            const text = row[column] ?? ''
            if (align === 'right') {
                doc.text(text, x + cellWidth - 4, y + 3, topRight)
            } else {
                doc.text(text, x + 4, y + 3, top)
            }
            x += cellWidth
        })
    })

    const totalsTop = tableTop + rows.length * rowHeight + 12
    view.totals.forEach(([label, value], index) => {
        doc.setFont(
            'Roboto',
            index === view.totals.length - 1 ? 'bold' : 'normal',
        )
        const y = totalsTop + index * 13
        doc.text(label, right - 195, y, top)
        doc.text(value, right, y, topRight)
    })
    const footerTop = doc.internal.pageSize.getHeight() - 36
    doc.setFont('Roboto', 'normal').setFontSize(7).setTextColor(muted)
    doc.text(view.footerLine, left, footerTop, top)
    doc.text(reportPageLabel(1, 1), right, footerTop, topRight)
}

const drawCatalog = (doc: jsPDF, scenario: ImagesScenario): void => {
    const images = scenario.images()
    const { widthPt, heightPt, columnGapPt, rowGapPt } = scenario.cell
    doc.setFontSize(9)
    scenario.pageRows.forEach((rows, page) => {
        if (page > 0) doc.addPage()
        rows.forEach((row, rowIndex) => {
            row.forEach(({ kind, index, caption }, columnIndex) => {
                const photo = kind === 'photo'
                const bytes = (photo ? images.photos : images.icons)[index]
                if (bytes === undefined)
                    throw new Error(`Missing ${kind} ${index}`)
                const x = 40 + columnIndex * (widthPt + columnGapPt)
                const y = 40 + rowIndex * (heightPt + 14 + rowGapPt)
                doc.addImage(
                    bytes,
                    photo ? 'JPEG' : 'PNG',
                    x,
                    y,
                    widthPt,
                    heightPt,
                )
                doc.text(caption, x, y + heightPt + 2, top)
            })
        })
    })
}

export const jspdfAdapter: Adapter = {
    setup: async ({ fonts, logo }) => {
        const regular = Buffer.from(fonts.regular.bytes).toString('base64')
        const medium = Buffer.from(fonts.bold.bytes).toString('base64')
        return {
            render: async (scenario) => {
                const doc = new jsPDF({
                    unit: 'pt',
                    format: 'a4',
                    compress: true,
                    putOnlyUsedFonts: true,
                })
                doc.addFileToVFS('Roboto-Regular.ttf', regular)
                doc.addFont('Roboto-Regular.ttf', 'Roboto', 'normal')
                if (scenario.kind === 'invoice') {
                    doc.addFileToVFS('Roboto-Medium.ttf', medium)
                    doc.addFont('Roboto-Medium.ttf', 'Roboto', 'bold')
                }
                doc.setFont('Roboto', 'normal').setProperties({
                    title: scenario.title,
                })
                switch (scenario.kind) {
                    case 'hello':
                        doc.setFontSize(12).text(scenario.text, 57, 42, top)
                        break
                    case 'invoice':
                        drawInvoice(doc, scenario.view, logo)
                        break
                    case 'images':
                        drawCatalog(doc, scenario)
                        break
                    default:
                        throw new Error(
                            `The jsPDF adapter does not implement ${scenario.id}`,
                        )
                }
                return new Uint8Array(doc.output('arraybuffer'))
            },
        }
    },
}
