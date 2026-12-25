import PdfKitDocument from 'pdfkit'
import { buffer } from 'node:stream/consumers'
import { reportPageLabel } from '../lib/text-report.ts'
import { chartLayout } from '../scenarios/charts.ts'
import type { InvoiceView } from '../scenarios/Types/invoice-view.types.ts'
import type {
    ChartsScenario,
    ImagesScenario,
    Scenario,
} from '../scenarios/Types/scenario.types.ts'
import type { Adapter } from './Types/adapter.types.ts'

const drawInvoice = (
    doc: PDFKit.PDFDocument,
    view: InvoiceView,
    logo: Buffer,
): void => {
    const left = doc.page.margins.left
    const width = doc.page.width - left - doc.page.margins.right
    doc.image(logo, left, 42, { width: 120, height: 36 })
    view.supplierLines.forEach((line, index) => {
        doc.font(index === 0 ? 'Medium' : 'Regular').fontSize(9)
        doc.text(line, left + 270, 42 + index * 12, {
            width: width - 270,
            align: 'right',
        })
    })
    doc.fontSize(7).fillColor('#6b7280').text(view.senderLine, left, 106)
    doc.fontSize(9).fillColor('#000000')
    view.recipientLines.forEach((line, index) => {
        doc.text(line, left, 121 + index * 12)
    })
    view.meta.forEach(([label, value], index) => {
        const y = 121 + index * 14
        doc.fillColor('#6b7280').text(label, left + 280, y)
        doc.fillColor('#000000').text(value, left + 370, y)
    })
    doc.font('Medium').fontSize(16).text(view.title, left, 192)

    // The invoice's one-page table has fixed positions. PDFKit's table
    // measures each cell again at the computed text width, which can wrap
    // and clip the last word even when it fits the column.
    const totalWeight = view.columns.reduce(
        (sum, column) => sum + column.weight,
        0,
    )
    const tableTop = 222
    const rowHeight = 16
    const rows = [view.columns.map(({ header }) => header), ...view.rows]
    doc.fontSize(9)
    rows.forEach((row, index) => {
        const y = tableTop + index * rowHeight
        if (index === 0) {
            doc.moveTo(left, y + rowHeight)
                .lineTo(left + width, y + rowHeight)
                .stroke()
        } else if (index % 2 === 0) {
            doc.rect(left, y, width, rowHeight).fill('#f3f4f6')
        }
        doc.font(index === 0 ? 'Medium' : 'Regular').fillColor('#000000')
        let x = left
        view.columns.forEach(({ align, weight }, column) => {
            const cellWidth = (width * weight) / totalWeight
            const value = row[column] ?? ''
            const textX =
                align === 'left'
                    ? x + 4
                    : x + cellWidth - 4 - doc.widthOfString(value)
            doc.text(value, textX, y + 3, { lineBreak: false })
            x += cellWidth
        })
    })

    const totalsTop = tableTop + rows.length * rowHeight + 12
    view.totals.forEach(([label, value], index) => {
        doc.font(index === view.totals.length - 1 ? 'Medium' : 'Regular')
        const y = totalsTop + index * 13
        doc.text(label, left + width - 195, y)
        doc.text(value, left + width - 100, y, { width: 100, align: 'right' })
    })
    const footerTop = doc.page.height - 36
    doc.font('Regular').fontSize(7).fillColor('#6b7280')
    doc.text(view.footerLine, left, footerTop, { lineBreak: false })
    const pageLabel = reportPageLabel(1, 1)
    doc.text(
        pageLabel,
        left + width - doc.widthOfString(pageLabel),
        footerTop,
        {
            lineBreak: false,
        },
    )
}

const drawCatalog = (
    doc: PDFKit.PDFDocument,
    scenario: ImagesScenario,
): void => {
    const images = scenario.images()
    const { widthPt, heightPt, columnGapPt, rowGapPt } = scenario.cell
    for (const rows of scenario.pageRows) {
        doc.addPage().fontSize(9)
        rows.forEach((row, rowIndex) => {
            row.forEach((cell, columnIndex) => {
                const x = 40 + columnIndex * (widthPt + columnGapPt)
                const y = 40 + rowIndex * (heightPt + 14 + rowGapPt)
                const bytes = (
                    cell.kind === 'photo' ? images.photos : images.icons
                )[cell.index]
                if (bytes === undefined)
                    throw new Error(`Missing ${cell.kind} ${cell.index}`)
                doc.image(
                    Buffer.from(
                        bytes.buffer,
                        bytes.byteOffset,
                        bytes.byteLength,
                    ),
                    x,
                    y,
                    {
                        width: widthPt,
                        height: heightPt,
                    },
                )
                doc.text(cell.caption, x, y + heightPt + 2, {
                    lineBreak: false,
                })
            })
        })
    }
}

const drawCharts = (
    doc: PDFKit.PDFDocument,
    scenario: ChartsScenario,
): void => {
    const { width, height, margin, gap, captionHeight, fontSize } = chartLayout
    for (const rows of scenario.pageRows) {
        doc.addPage().fontSize(fontSize)
        rows.forEach((row, rowIndex) => {
            row.forEach((chart, columnIndex) => {
                const x = margin + columnIndex * (width + gap)
                const y = margin + rowIndex * (height + captionHeight + gap)
                doc.save().translate(x, y)
                for (const trace of chart.traces) {
                    doc.path(trace.d)
                        .lineWidth(trace.strokeWidth)
                        .stroke(trace.stroke)
                }
                doc.restore().text(chart.caption, x, y + height, {
                    lineBreak: false,
                })
            })
        })
    }
}

const draw = (
    doc: PDFKit.PDFDocument,
    scenario: Scenario,
    logo: Buffer,
): void => {
    switch (scenario.kind) {
        case 'hello':
            doc.fontSize(12).text(scenario.text)
            break
        case 'invoice':
            drawInvoice(doc, scenario.view, logo)
            break
        case 'images':
            drawCatalog(doc, scenario)
            break
        case 'charts':
            drawCharts(doc, scenario)
            break
        default:
            throw new Error(
                `The PDFKit adapter does not implement ${scenario.id}`,
            )
    }
}

export const pdfkitAdapter: Adapter = {
    setup: async ({ fonts, logo }) => {
        const regular = Buffer.from(fonts.regular.bytes)
        const medium = Buffer.from(fonts.bold.bytes)
        const logoBytes = Buffer.from(logo.png)
        return {
            render: async (scenario) => {
                const doc = new PdfKitDocument({
                    size: 'A4',
                    autoFirstPage:
                        scenario.kind !== 'charts' &&
                        scenario.kind !== 'images',
                    margins: { top: 42, left: 57, right: 57, bottom: 64 },
                    info: { Title: scenario.title },
                })
                doc.registerFont('Regular', regular)
                    .registerFont('Medium', medium)
                    .font('Regular')
                draw(doc, scenario, logoBytes)
                const bytes = buffer(doc)
                doc.end()
                return bytes
            },
        }
    },
}
