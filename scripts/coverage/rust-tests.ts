// Test code below core/src, found by its `#[cfg(test)]` attribute instead of
// file names. cargo-llvm-cov reports test-only items of production files and
// test modules with other names as if they were part of the engine.
import { posix } from 'node:path'

/** Test-only lines (from 1) by file; `all` for files that hold only tests. */
export type RustTestCode = ReadonlyMap<string, ReadonlySet<number> | 'all'>

interface TestItems {
    readonly lines: ReadonlySet<number>
    /** Files and directories of the `#[cfg(test)] mod name;` items. */
    readonly modules: readonly string[]
}

/** The test code of Rust files, given as their sources by path. */
export function rustTestCode(
    sources: ReadonlyMap<string, string>,
): RustTestCode {
    const items = new Map(
        Array.from(sources, ([path, source]) => [
            path,
            testItems(path, source),
        ]),
    )
    const modules = new Set(
        Array.from(items.values()).flatMap((found) => found.modules),
    )
    function onlyTests(path: string): boolean {
        return (
            modules.has(path) ||
            Array.from(modules).some((module) => path.startsWith(`${module}/`))
        )
    }
    // A test file can place its own modules elsewhere with `#[path]`.
    for (const [path, source] of sources) {
        if (!onlyTests(path)) continue
        for (const [, file] of source.matchAll(/^#\[path = "([^"]+)"\]/gm)) {
            modules.add(posix.join(posix.dirname(path), file ?? ''))
        }
    }
    return new Map(
        Array.from(items, ([path, { lines }]) => [
            path,
            onlyTests(path) ? 'all' : lines,
        ]),
    )
}

/**
 * Finds the items behind `#[cfg(test)]` or `#[cfg(all(test, …))]`. rustfmt
 * puts the attribute on its own line and the item's last line at the same
 * indentation, so no Rust parser is needed. `any(test, …)` also compiles
 * for a product and is not test-only.
 */
function testItems(path: string, source: string): TestItems {
    const text = source.split(/\r?\n/)
    const lines = new Set<number>()
    const modules: string[] = []
    for (let start = 0; start < text.length; start++) {
        const indent = /^(\s*)#\[cfg\((?:test\)|all\(test,)/.exec(
            text[start] ?? '',
        )?.[1]
        if (indent === undefined) continue
        let item = start + 1
        while (/^\s*(?:#\[|\/\/)/.test(text[item] ?? '')) item++
        const end = itemEnd(text, item, indent)
        for (let line = start; line <= end; line++) lines.add(line + 1)
        const name = /^\s*(?:pub(?:\(\w+\))? )?mod (\w+);$/.exec(
            text[item] ?? '',
        )?.[1]
        if (name !== undefined) {
            const custom = /#\[path = "([^"]+)"\]/.exec(
                text.slice(start, item).join('\n'),
            )?.[1]
            modules.push(...moduleFiles(path, name, custom))
        }
        start = end
    }
    return { lines, modules }
}

/** The index of the last line of the item that starts at `item`. */
function itemEnd(text: readonly string[], item: number, indent: string) {
    if (/[;,}]$/.test(text[item] ?? '')) return item
    const end = text.findIndex(
        (line, index) =>
            index > item &&
            line.startsWith(indent) &&
            /^[)\]}]+[;,]?$/.test(line.slice(indent.length)),
    )
    if (end === -1) throw new Error(`No end of the test item: ${text[item]}`)
    return end
}

/** Where Rust looks for `mod name;`: a file and the directory next to it. */
function moduleFiles(path: string, name: string, custom?: string): string[] {
    const directory = posix.dirname(path)
    if (custom !== undefined) return [posix.join(directory, custom)]
    const base = posix.basename(path, '.rs')
    const children = ['lib', 'mod'].includes(base)
        ? directory
        : posix.join(directory, base)
    return [posix.join(children, `${name}.rs`), posix.join(children, name)]
}
