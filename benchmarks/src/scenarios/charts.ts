import type { Chart, ChartsScenario } from './Types/scenario.types.ts'

export const chartLayout = {
    width: 218,
    height: 96,
    margin: 40,
    gap: 16,
    captionHeight: 12,
    fontSize: 9,
}

export const chartSvg = ({ traces }: Chart): string => {
    const { width, height } = chartLayout
    const paths = traces.map(
        ({ d, stroke, strokeWidth }) =>
            `<path d="${d}" fill="none" stroke="${stroke}" stroke-width="${strokeWidth}"/>`,
    )
    return `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}">${paths.join('')}</svg>`
}

const chart = (index: number): Chart => {
    const points = Array.from({ length: 10 }, (_, month) => {
        const x = 14 + month * 22
        const y =
            81 - month * 4 - ((index * 17 + month * 13 + index * month) % 31)
        return `${month === 0 ? 'M' : 'L'}${x} ${y}`
    }).join(' ')
    return {
        caption: `Revenue trend ${String(index + 1).padStart(2, '0')}`,
        traces: [
            { d: 'M12 8 V84 H212', stroke: '#64748b', strokeWidth: 1 },
            { d: points, stroke: '#0f766e', strokeWidth: 2 },
        ],
    }
}

const pageRows = Array.from({ length: 2 }, (_, page) =>
    Array.from({ length: 5 }, (_unused, row) => {
        const first = page * 10 + row * 2
        return [chart(first), chart(first + 1)]
    }),
)
const captions = pageRows.flat(2).map((entry) => entry.caption)

export const chartsScenario: ChartsScenario = {
    id: 's7',
    kind: 'charts',
    title: 'Twenty SVG line charts',
    pages: pageRows.length,
    pageRows,
    expectedText: captions,
    allText: captions,
    minPaths: pageRows
        .flat(2)
        .reduce((total, entry) => total + entry.traces.length, 0),
    note: 'The adapters share plot coordinates, strokes, captions and page layout. The gate checks every caption and vector paths in the output.',
}
