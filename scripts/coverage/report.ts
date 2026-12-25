import type { Coverage } from './lcov.ts'

/** Covered and executable lines of a file, a module or a language. */
export interface LineCount {
    readonly name: string
    readonly covered: number
    readonly total: number
}

function percent({ covered, total }: LineCount): string {
    return `${((100 * covered) / total).toFixed(2)} %`
}

function sum(name: string, counts: readonly LineCount[]): LineCount {
    return {
        name,
        covered: counts.reduce((lines, count) => lines + count.covered, 0),
        total: counts.reduce((lines, count) => lines + count.total, 0),
    }
}

/** Files with executable lines; type-only files have none. */
function fileCounts(coverage: Coverage): LineCount[] {
    return Array.from(coverage, ([name, lines]) => ({
        name,
        covered: Array.from(lines.values()).filter((count) => count > 0).length,
        total: lines.size,
    })).filter(({ total }) => total > 0)
}

export function totalCount(name: string, coverage: Coverage): LineCount {
    return sum(name, fileCounts(coverage))
}

function table(
    heading: string,
    counts: readonly LineCount[],
    largestGapsFirst: boolean,
): string {
    const rows = largestGapsFirst
        ? counts.toSorted((a, b) => b.total - b.covered - (a.total - a.covered))
        : counts
    return [
        `| ${heading} | Covered | Lines | Coverage |`,
        '| --- | ---: | ---: | ---: |',
        ...rows.map(
            (count) =>
                `| ${count.name} | ${count.covered} | ${count.total} | ${percent(count)} |`,
        ),
    ].join('\n')
}

/** The totals of the measured languages as a Markdown table. */
export function totalsTable(totals: readonly LineCount[]): string {
    return table('Language', totals, false)
}

/**
 * The modules directly below `root` and the files with the most uncovered
 * lines, as Markdown.
 */
export function coverageDetails(
    name: string,
    root: string,
    coverage: Coverage,
): string {
    const files = fileCounts(coverage)
    const modules = new Map<string, LineCount[]>()
    for (const file of files) {
        const path = file.name.slice(root.length + 1)
        const module = path.replace(/(?:\/.*|\.\w+)$/, '')
        modules.set(module, [...(modules.get(module) ?? []), file])
    }
    const largestGaps = table('File', files, true).split('\n').slice(0, 22)
    return [
        `### ${name} by module`,
        table(
            `\`${root}/\``,
            Array.from(modules, ([module, counts]) => sum(module, counts)),
            true,
        ),
        `### ${name} files with the most uncovered lines`,
        largestGaps.join('\n'),
    ].join('\n\n')
}
