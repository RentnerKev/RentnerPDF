/** Execution counts by line number (from 1) of one source file. */
export type LineHits = Map<number, number>

/** Line counts by source path relative to the repository, with `/`. */
export type Coverage = Map<string, LineHits>

/** Adds counts to a file; a line keeps the highest count it was given. */
export function addLines(
    coverage: Coverage,
    file: string,
    lines: Iterable<readonly [number, number]>,
): void {
    const hits = coverage.get(file) ?? new Map<number, number>()
    for (const [line, count] of lines) {
        hits.set(line, Math.max(count, hits.get(line) ?? 0))
    }
    coverage.set(file, hits)
}

/**
 * Reads the line records (`DA`) of an LCOV report. `sourcePath` turns the
 * reported path into the repository path, or `undefined` to leave it out.
 */
export function readLcov(
    report: string,
    sourcePath: (reported: string) => string | undefined,
): Coverage {
    const coverage: Coverage = new Map()
    for (const record of report.split('end_of_record')) {
        const reported = /^SF:(.+)$/m.exec(record)?.[1]?.trim()
        const file = reported === undefined ? undefined : sourcePath(reported)
        if (file === undefined) continue
        addLines(
            coverage,
            file,
            Array.from(
                record.matchAll(/^DA:(\d+),(\d+)/gm),
                ([, line, count]) => [Number(line), Number(count)] as const,
            ),
        )
    }
    return coverage
}

/** All lines of several measurements of the same sources. */
export function mergeCoverage(measured: readonly Coverage[]): Coverage {
    const merged: Coverage = new Map()
    for (const coverage of measured) {
        for (const [file, lines] of coverage) addLines(merged, file, lines)
    }
    return merged
}

/** The line records of a coverage, for {@link readLcov}. */
export function formatLcov(coverage: Coverage): string {
    return Array.from(coverage, ([file, lines]) =>
        [
            `SF:${file}`,
            ...Array.from(lines, ([line, count]) => `DA:${line},${count}`),
            'end_of_record\n',
        ].join('\n'),
    ).join('')
}
