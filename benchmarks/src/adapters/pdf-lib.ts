import fontkit from '@pdf-lib/fontkit'
import {
    PageSizes,
    PDFDocument,
    rgb,
    type PDFPage,
    type PDFFont,
} from 'pdf-lib'
import { reportPageLabel } from '../lib/text-report.ts'
import { chartLayout } from '../scenarios/charts.ts'
import type { InvoiceView } from '../scenarios/Types/invoice-view.types.ts'
import type {
    ChartsScenario,
    ImagesScenario,
} from '../scenarios/Types/scenario.types.ts'
import type { Adapter, Assets } from './Types/adapter.types.ts'

const color = (hex: string) => {
    const value = Number.parseInt(hex.slice(1), 16)
    return rgb(
        (value >> 16) / 255,
        ((value >> 8) & 255) / 255,
        (value & 255) / 255,
    )
}
const muted = color('#6b7280')
const stripe = color('#f3f4f6')

const text =
    (page: PDFPage, font: PDFFont, size: number) =>
    (
        value: string,
        x: number,
        top: number,
        options: {
            align?: 'left' | 'right'
            color?: ReturnType<typeof rgb>
        } = {},
    ): void => {
        page.drawText(value, {
            font,
            size,
            x:
                options.align === 'right'
                    ? x - font.widthOfTextAtSize(value, size)
                    : x,
            y:
                page.getHeight() -
                top -
                font.heightAtSize(size, { descender: false }),
            ...(options.color === undefined ? {} : { color: options.color }),
        })
    }

const invoice = async (
    doc: PDFDocument,
    view: InvoiceView,
    regular: PDFFont,
    medium: PDFFont,
    logo: Assets['logo'],
): Promise<void> => {
    const page = doc.addPage(PageSizes.A4)
    const left = 57
    const right = page.getWidth() - left
    const width = right - left
    const height = page.getHeight()
    const normal = text(page, regular, 9)
    const bold = text(page, medium, 9)
    const small = text(page, regular, 7)
    const alignRight = { align: 'right' } as const

    page.drawImage(await doc.embedPng(logo.png), {
        x: left,
        y: height - 42 - logo.heightPt,
        width: logo.widthPt,
        height: logo.heightPt,
    })
    view.supplierLines.forEach((value, index) => {
        const label = index === 0 ? bold : normal
        label(value, right, 42 + index * 12, alignRight)
    })
    small(view.senderLine, left, 106, { color: muted })
    view.recipientLines.forEach((value, index) =>
        normal(value, left, 121 + index * 12),
    )
    view.meta.forEach(([label, value], index) => {
        normal(label, left + 280, 121 + index * 14, { color: muted })
        normal(value, left + 370, 121 + index * 14)
    })
    text(page, medium, 16)(view.title, left, 192)

    const rows = [view.columns.map(({ header }) => header), ...view.rows]
    const weightSum = view.columns.reduce((sum, { weight }) => sum + weight, 0)
    const tableTop = 222
    const rowHeight = 16
    rows.forEach((row, index) => {
        const top = tableTop + index * rowHeight
        const y = height - top - rowHeight
        if (index === 0) {
            page.drawLine({
                start: { x: left, y },
                end: { x: right, y },
                thickness: 1,
            })
        } else if (index % 2 === 0) {
            page.drawRectangle({
                x: left,
                y,
                width,
                height: rowHeight,
                color: stripe,
            })
        }
        const label = index === 0 ? bold : normal
        let x = left
        view.columns.forEach(({ weight, align }, column) => {
            const cell = (width * weight) / weightSum
            label(
                row[column] ?? '',
                align === 'left' ? x + 4 : x + cell - 4,
                top + 3,
                { align },
            )
            x += cell
        })
    })

    const totalsTop = tableTop + rows.length * rowHeight + 12
    view.totals.forEach(([label, value], index) => {
        const total = index === view.totals.length - 1 ? bold : normal
        total(label, right - 195, totalsTop + index * 13)
        total(value, right, totalsTop + index * 13, alignRight)
    })
    small(view.footerLine, left, height - 36, { color: muted })
    small(reportPageLabel(1, 1), right, height - 36, {
        ...alignRight,
        color: muted,
    })
}

const catalog = async (
    doc: PDFDocument,
    scenario: ImagesScenario,
    font: PDFFont,
): Promise<void> => {
    const { photos, icons } = scenario.images()
    const [jpegs, pngs] = await Promise.all([
        Promise.all(photos.map(async (photo) => doc.embedJpg(photo))),
        Promise.all(icons.map(async (icon) => doc.embedPng(icon))),
    ])
    const { widthPt, heightPt, columnGapPt, rowGapPt } = scenario.cell
    for (const rows of scenario.pageRows) {
        const page = doc.addPage(PageSizes.A4)
        const caption = text(page, font, 9)
        rows.forEach((row, rowIndex) =>
            row.forEach((cell, columnIndex) => {
                const image = (cell.kind === 'photo' ? jpegs : pngs)[cell.index]
                if (image === undefined)
                    throw new Error(`Missing ${cell.kind} ${cell.index}`)
                const x = 40 + columnIndex * (widthPt + columnGapPt)
                const top = 40 + rowIndex * (heightPt + 14 + rowGapPt)
                page.drawImage(image, {
                    x,
                    y: page.getHeight() - top - heightPt,
                    width: widthPt,
                    height: heightPt,
                })
                caption(cell.caption, x, top + heightPt + 2)
            }),
        )
    }
}

const charts = (
    doc: PDFDocument,
    scenario: ChartsScenario,
    font: PDFFont,
): void => {
    const { width, height, margin, gap, captionHeight, fontSize } = chartLayout
    for (const rows of scenario.pageRows) {
        const page = doc.addPage(PageSizes.A4)
        const caption = text(page, font, fontSize)
        rows.forEach((row, rowIndex) =>
            row.forEach((chart, columnIndex) => {
                const x = margin + columnIndex * (width + gap)
                const top = margin + rowIndex * (height + captionHeight + gap)
                for (const trace of chart.traces) {
                    page.drawSvgPath(trace.d, {
                        x,
                        y: page.getHeight() - top,
                        borderColor: color(trace.stroke),
                        borderWidth: trace.strokeWidth,
                    })
                }
                caption(chart.caption, x, top + height)
            }),
        )
    }
}

export const pdfLibAdapter: Adapter = {
    setup: async ({ fonts, logo }) => ({
        render: async (scenario) => {
            const doc = await PDFDocument.create()
            doc.registerFontkit(fontkit)
            doc.setTitle(scenario.title)
            const regular = await doc.embedFont(fonts.regular.bytes, {
                subset: true,
            })
            switch (scenario.kind) {
                case 'hello':
                    text(doc.addPage(PageSizes.A4), regular, 12)(
                        scenario.text,
                        57,
                        42,
                    )
                    break
                case 'invoice':
                    await invoice(
                        doc,
                        scenario.view,
                        regular,
                        await doc.embedFont(fonts.bold.bytes, { subset: true }),
                        logo,
                    )
                    break
                case 'images':
                    await catalog(doc, scenario, regular)
                    break
                case 'charts':
                    charts(doc, scenario, regular)
                    break
                default:
                    throw new Error(
                        `The pdf-lib adapter does not implement ${scenario.id}`,
                    )
            }
            // Content, images and fonts remain compressed. The gate inspects
            // plain PDF object dictionaries, as with the other adapters.
            return doc.save({ useObjectStreams: false })
        },
    }),
}
