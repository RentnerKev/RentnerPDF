import { existsSync } from 'node:fs'
import { resolve } from 'node:path'

/** A build of the package that the measurements run. */
export interface PackageVersion {
    readonly name: 'current' | 'baseline'
    readonly dist: string
    readonly wasm: string
    /** Whether its `PdfPreview` draws pages; older ones show the PDF. */
    readonly isLive: boolean
}

const version = (
    name: PackageVersion['name'],
    root: string,
): PackageVersion => {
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
export const editBundle = ({ name }: PackageVersion): string =>
    resolve(output, name)

/** Where `prepare.ts` writes the PDF viewer page of a version. */
export const viewerBundle = ({ name }: PackageVersion): string =>
    resolve(output, name, 'viewer')

/** The viewers of other packages; each page is a bundle of its own. */
export const otherViewers = {
    'react-pdf': 'react-pdf.tsx',
    pdfjs: 'pdfjs.ts',
} as const

export const otherBundle = (name: keyof typeof otherViewers): string =>
    resolve(output, name)
