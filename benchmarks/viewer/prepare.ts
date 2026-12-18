import { mkdir } from 'node:fs/promises'
import { resolve } from 'node:path'
import type { BunPlugin } from 'bun'
import { PDFDocument, rgb } from 'pdf-lib'
import { rentnerPdfAdapter } from '../src/adapters/rentnerpdf.ts'
import { loadAssets } from '../src/lib/assets.ts'
import { scenarios } from '../src/scenarios/index.ts'
import { editBundle, editVersions } from './edit-bundles.ts'

const output = resolve(import.meta.dir, '../results/viewer')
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
const result = await Bun.build({
    entrypoints: ['rentner.tsx', 'react-pdf.tsx', 'pdfjs.ts'].map((name) =>
        resolve(import.meta.dir, name),
    ),
    splitting: false,
    target: 'browser',
    format: 'esm',
    minify: true,
    define: { 'process.env.NODE_ENV': '"production"' },
    outdir: output,
    plugins: [sharedReact],
})
if (!result.success) throw new AggregateError(result.logs, 'Viewer bundles')

// The edited document once per version, each with its own package.
for (const version of editVersions) {
    // eslint-disable-next-line no-await-in-loop -- one log at a time
    const bundle = await Bun.build({
        entrypoints: ['edit-page.tsx', 'edit-worker.ts'].map((name) =>
            resolve(import.meta.dir, name),
        ),
        splitting: true,
        target: 'browser',
        format: 'esm',
        minify: true,
        define: { 'process.env.NODE_ENV': '"production"' },
        outdir: editBundle(version),
        plugins: [
            sharedReact,
            {
                name: 'package-version',
                setup(build) {
                    build.onResolve(
                        { filter: /^\.\.\/\.\.\/dist\// },
                        ({ path }) => ({
                            path: resolve(
                                version.dist,
                                path.slice('../../dist/'.length),
                            ),
                        }),
                    )
                },
            },
        ],
    })
    if (!bundle.success)
        throw new AggregateError(bundle.logs, `Edit bundle: ${version.name}`)
}

const renderer = await rentnerPdfAdapter.setup(await loadAssets())
await Promise.all(
    (['s2', 's3', 's12'] as const).map(async (id) => {
        const source = await renderer.render(scenarios[id])
        const pdf = await PDFDocument.load(source, { updateMetadata: false })
        if (pdf.getPageCount() !== scenarios[id].pages)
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
