import { existsSync, readFileSync } from 'node:fs'
import { resolve } from 'node:path'

/** A build of the package that the measurements run. */
export interface PackageVersion {
    readonly name: 'current' | 'baseline'
    readonly dist: string
    readonly wasm: string
    /** Whether its `PdfPreview` draws pages; older ones show the PDF. */
    readonly isLive: boolean
}

function version(name: PackageVersion['name'], root: string): PackageVersion {
    const dist = resolve(root, 'dist')
    const wasm = resolve(root, 'web/src/wasm/pkg')
    for (const path of [dist, wasm])
        if (!existsSync(path)) throw new Error(`Build ${path} first`)
    return { name, dist, wasm, isLive: existsSync(resolve(dist, 'preview')) }
}

const current = resolve(import.meta.dirname, '../..')
/** A built checkout of the release to compare with. */
const baseline = process.env.RENTNERPDF_BASELINE

export const versions: readonly PackageVersion[] = [
    version('current', current),
    ...(baseline ? [version('baseline', resolve(current, baseline))] : []),
]

const output = resolve(import.meta.dirname, '../results/viewer')

/** Where `prepare.ts` writes the page and the worker of a version. */
export function editBundle({ name }: PackageVersion): string {
    return resolve(output, name)
}

/** Where `prepare.ts` writes the PDF viewer page of a version. */
export function viewerBundle({ name }: PackageVersion): string {
    return resolve(output, name, 'viewer')
}

/** The viewers of other packages; each has a folder of its own. */
export type OtherViewer = 'react-pdf' | 'pdfjs'

export function otherBundle(name: OtherViewer): string {
    return resolve(output, name)
}

/** Lists the scripts that a page imports from the start. */
export function importsFile(page: string): string {
    return `${page}.imports.json`
}

/**
 * The scripts that `page` in `folder` needs from the start, apart from its
 * own. Bundlers such as Vite name them in the HTML, so that the browser does
 * not wait for the first script to find the others.
 */
export function pageImports(folder: string, page: string): string[] {
    return JSON.parse(readFileSync(resolve(folder, importsFile(page)), 'utf8'))
}
