import { mkdir, rm } from 'node:fs/promises'
import { basename, extname, resolve } from 'node:path'
import type { BunPlugin } from 'bun'
import { PDFDocument, rgb } from 'pdf-lib'
import { pdfmakeAdapter } from '../src/adapters/pdfmake.ts'
import { rentnerPdfAdapter } from '../src/adapters/rentnerpdf.ts'
import { loadAssets } from '../src/lib/assets.ts'
import { scenarios } from '../src/scenarios/index.ts'
import {
    editBundle,
    importsFile,
    otherBundle,
    versions,
    viewerBundle,
    type PackageVersion,
} from './bundles.ts'
import { documentIds, documents } from './documents.ts'

const output = resolve(import.meta.dir, '../results/viewer')
// Chunk names hold a hash, so old ones would stay behind.
await rm(output, { recursive: true, force: true })
await mkdir(output, { recursive: true })
// One React for every package. `react-dom/server` stays with the bundler,
// which picks its browser build.
const sharedReact: BunPlugin = {
    name: 'shared-react',
    setup(build) {
        build.onResolve(
            { filter: /^react(\/jsx-runtime|-dom|-dom\/client)?$/ },
            ({ path }) => ({ path: Bun.resolveSync(path, import.meta.dir) }),
        )
    },
}

/** Replaces the package of this checkout with the one of `version`. */
function packageOf({ dist }: PackageVersion): BunPlugin {
    return {
        name: 'package-version',
        setup(build) {
            build.onResolve({ filter: /^\.\.\/\.\.\/dist\// }, ({ path }) => ({
                path: resolve(dist, path.slice('../../dist/'.length)),
            }))
        },
    }
}

const scanner = new Bun.Transpiler({ loader: 'js' })

// Applications load the parts of a package that it imports on demand from
// chunks of their own, so every page is built that way.
async function bundle(
    names: readonly string[],
    outdir: string,
    plugins: readonly BunPlugin[] = [],
): Promise<void> {
    const result = await Bun.build({
        entrypoints: names.map((name) => resolve(import.meta.dir, name)),
        splitting: true,
        target: 'browser',
        format: 'esm',
        minify: true,
        define: { 'process.env.NODE_ENV': '"production"' },
        outdir,
        plugins: [sharedReact, ...plugins],
    })
    if (!result.success)
        throw new AggregateError(result.logs, `Bundle of ${names.join()}`)
    await Promise.all(
        names.map(async (name) => {
            const page = basename(name, extname(name))
            const imports = await staticImports(resolve(outdir, `${page}.js`))
            await Bun.write(
                resolve(outdir, importsFile(page)),
                JSON.stringify(imports),
            )
        }),
    )
}

/** The names of the scripts that a script imports statically, and theirs. */
async function staticImports(script: string): Promise<string[]> {
    const found = new Set<string>()
    async function visit(path: string): Promise<void> {
        const code = await Bun.file(path).text()
        for (const { kind, path: name } of scanner.scanImports(code)) {
            const file = resolve(path, '..', name)
            if (kind !== 'import-statement' || found.has(basename(file)))
                continue
            found.add(basename(file))
            // eslint-disable-next-line no-await-in-loop -- a few small files
            await visit(file)
        }
    }
    await visit(script)
    return [...found]
}

await bundle(['react-pdf.tsx'], otherBundle('react-pdf'))
await bundle(['pdfjs.ts'], otherBundle('pdfjs'))
// On its own, so that it shares no scripts with the page above.
await bundle(['draw-pdfjs.ts'], otherBundle('pdfjs'))
// The viewer, the drawing and the edited document once per version.
for (const version of versions) {
    const plugins = [packageOf(version)]
    // eslint-disable-next-line no-await-in-loop -- one log at a time
    await bundle(['rentner.tsx'], viewerBundle(version), plugins)
    // eslint-disable-next-line no-await-in-loop -- one log at a time
    await bundle(['draw-rentner.ts'], viewerBundle(version), plugins)
    // eslint-disable-next-line no-await-in-loop -- one log at a time
    await bundle(
        ['edit-page.tsx', 'edit-worker.ts'],
        editBundle(version),
        plugins,
    )
}

const assets = await loadAssets()
const writers = {
    rentnerpdf: await rentnerPdfAdapter.setup(assets),
    pdfmake: await pdfmakeAdapter.setup(assets),
}
await Promise.all(
    documentIds.map(async (id) => {
        const scenario = scenarios[documents[id].scenario]
        const source = await writers[documents[id].writer].render(scenario)
        const pdf = await PDFDocument.load(source, { updateMetadata: false })
        if (pdf.getPageCount() !== scenario.pages)
            throw new Error('Unexpected page count for ' + id)
        const first = pdf.getPage(0)
        const { width, height } = first.getSize()
        // Both markers must reach the compositor. The iframe's load event also
        // fires for a blank viewer shell and is not a page-paint measurement.
        first.drawRectangle({
            x: 16,
            y: height - 32,
            width: 16,
            height: 16,
            color: rgb(1, 0, 0.75),
        })
        first.drawRectangle({
            x: width - 32,
            y: 16,
            width: 16,
            height: 16,
            color: rgb(0, 1, 0.25),
        })
        const bytes = await pdf.save({ useObjectStreams: false })
        console.log(id, pdf.getPageCount(), width, height, bytes.length)
        await Bun.write(resolve(output, id + '.pdf'), bytes)
    }),
)
