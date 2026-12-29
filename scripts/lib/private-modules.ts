import { dirname, resolve } from 'node:path'

/**
 * The modules that `entry` loads with it and that no other module of `code`
 * imports, except modules of the same set. A bundle of the entry can take
 * them in: nothing else asks for their files. `code` holds the package's
 * JavaScript by absolute path; `published` paths stay files, and so do
 * modules that locate assets next to themselves.
 */
export function privateModules(
    entry: string,
    code: ReadonlyMap<string, string>,
    published: readonly string[],
): Set<string> {
    const parser = new Bun.Transpiler({ loader: 'js' })
    const imports = new Map(
        Array.from(code, ([path, source]) => [
            path,
            parser
                .scanImports(source)
                .filter(({ path: specifier }) => specifier.startsWith('.'))
                .map(({ kind, path: specifier }) => ({
                    lazy: kind !== 'import-statement',
                    path: resolve(dirname(path), specifier),
                })),
        ]),
    )
    const modules = new Set([entry])
    for (const path of modules)
        for (const { lazy, path: imported } of imports.get(path) ?? [])
            if (!lazy && imports.has(imported)) modules.add(imported)

    // Everything else stays a file and keeps the files that it imports. So
    // does what a module only loads when it needs it.
    const deferred = new Set(
        [...imports.values()]
            .flat()
            .filter(({ lazy }) => lazy)
            .map(({ path }) => path),
    )
    const kept = [...imports.keys()].filter(
        (path) =>
            path !== entry &&
            (!modules.has(path) ||
                deferred.has(path) ||
                published.includes(path) ||
                code.get(path)?.includes('import.meta')),
    )
    for (const path of [entry, ...kept]) modules.delete(path)
    for (const path of kept)
        for (const { path: imported } of imports.get(path) ?? [])
            if (modules.delete(imported)) kept.push(imported)
    return modules
}
