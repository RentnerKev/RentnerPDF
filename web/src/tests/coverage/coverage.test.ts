// What `bun run coverage` counts and what it leaves out.
import { expect, test } from 'bun:test'
import {
    addLines,
    readLcov,
    type Coverage,
} from '../../../../scripts/coverage/lcov.ts'
import {
    coverageDetails,
    totalCount,
} from '../../../../scripts/coverage/report.ts'
import { rustTestCode } from '../../../../scripts/coverage/rust-tests.ts'
import { typeScriptSources } from '../../../../scripts/coverage/sources.ts'

const testLines = (source: string) => {
    const lines = rustTestCode(new Map([['core/src/lib.rs', source]])).get(
        'core/src/lib.rs',
    )
    return lines instanceof Set ? Array.from(lines) : lines
}

test('Rust items behind cfg(test) are test code, the code around them is not', () => {
    const source = `use std::fmt;
#[cfg(test)]
use std::io;

#[cfg(test)]
#[derive(Debug)]
struct Probe {
    size: usize,
}

impl Page {
    #[cfg(test)]
    fn probe(&self) -> usize {
        if self.empty {
            return 0;
        }
        1
    }

    fn size(&self) -> usize { 1 }
}

#[cfg(all(test, feature = "viewer"))]
mod tests {
    #[test]
    fn works() {}
}
`
    expect(testLines(source)).toEqual([
        2, 3, 5, 6, 7, 8, 9, 12, 13, 14, 15, 16, 17, 18, 23, 24, 25, 26, 27,
    ])
})

test('Rust code that also exists outside of tests counts', () => {
    const source = `#[cfg(any(test, feature = "viewer"))]
fn shared() {}
#[cfg(not(test))]
fn product() {}
#[cfg_attr(test, derive(Debug))]
struct Plain;
`
    expect(testLines(source)).toEqual([])
})

test('Rust test modules are found whatever their files are called', () => {
    const code = rustTestCode(
        new Map([
            ['core/src/lib.rs', '#[cfg(test)]\nmod checks;\nmod page;\n'],
            ['core/src/checks.rs', 'mod deep;\n'],
            ['core/src/checks/deep.rs', '#[path = "../../shared/pdf.rs"]\n'],
            ['core/shared/pdf.rs', 'fn open() {}\n'],
            ['core/src/page.rs', '#[cfg(test)]\nmod tests;\nfn page() {}\n'],
            ['core/src/page/tests.rs', 'fn helper() {}\n'],
            ['core/src/page/size.rs', 'fn size() {}\n'],
        ]),
    )
    const onlyTests = Array.from(code)
        .filter(([, lines]) => lines === 'all')
        .map(([path]) => path)
    expect(onlyTests).toEqual([
        'core/src/checks.rs',
        'core/src/checks/deep.rs',
        'core/shared/pdf.rs',
        'core/src/page/tests.rs',
    ])
})

test('a line keeps its highest count from all reports', () => {
    const report = `SF:web/src/a.ts
DA:1,3
DA:2,0
end_of_record
SF:other/b.ts
DA:1,1
end_of_record
SF:web/src/a.ts
DA:2,1
DA:3,0
end_of_record
`
    const coverage = readLcov(report, (path) =>
        path.startsWith('web/src/') ? path : undefined,
    )
    addLines(coverage, 'web/src/a.ts', [[1, 0]])
    expect(Array.from(coverage)).toEqual([
        [
            'web/src/a.ts',
            new Map([
                [1, 3],
                [2, 1],
                [3, 0],
            ]),
        ],
    ])
})

/** The line counts of a file with covered lines followed by uncovered ones. */
const lines = (covered: number, uncovered: number) =>
    new Map(
        Array.from({ length: covered + uncovered }, (_, line) => [
            line + 1,
            line < covered ? 1 : 0,
        ]),
    )

test('the report adds up files and puts the largest gaps first', () => {
    const coverage: Coverage = new Map([
        ['web/src/pdf/small.ts', lines(9, 1)],
        ['web/src/pdf/large.ts', lines(10, 20)],
        ['web/src/index.ts', lines(5, 0)],
        ['web/src/types.ts', lines(0, 0)],
    ])
    expect(totalCount('TypeScript', coverage)).toEqual({
        name: 'TypeScript',
        covered: 24,
        total: 45,
    })
    const rows = coverageDetails('TypeScript', 'web/src', coverage)
        .split('\n')
        .filter((line) => /\d/.test(line))
    expect(rows).toEqual([
        '| pdf | 19 | 40 | 47.50 % |',
        '| index | 5 | 5 | 100.00 % |',
        '| web/src/pdf/large.ts | 10 | 30 | 33.33 % |',
        '| web/src/pdf/small.ts | 9 | 10 | 90.00 % |',
        '| web/src/index.ts | 5 | 5 | 100.00 % |',
    ])
})

test('every source file of the package counts', () => {
    const sources = typeScriptSources()
    expect(sources).toContain('web/src/index.ts')
    expect(sources).toContain('web/src/viewer/worker.ts')
    expect(sources).toContain('web/src/wasm/abi.ts')
    expect(sources.filter((path) => path.includes('/tests/'))).toEqual([])
})
