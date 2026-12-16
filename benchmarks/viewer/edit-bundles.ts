import { existsSync } from 'node:fs'
import { resolve } from 'node:path'

/** A build of the package that the edit-to-visible measurement runs. */
export interface EditVersion {
    readonly name: 'current' | 'baseline'
    readonly dist: string
    readonly wasm: string
    /** Whether its `PdfPreview` draws pages; older ones show the PDF. */
    readonly isLive: boolean
}

const version = (name: EditVersion['name'], root: string): EditVersion => {
    const dist = resolve(root, 'dist')
    const wasm = resolve(root, 'web/src/wasm/pkg')
    for (const path of [dist, wasm])
        if (!existsSync(path)) throw new Error(`Build ${path} first`)
    return { name, dist, wasm, isLive: existsSync(resolve(dist, 'preview')) }
}

const current = resolve(import.meta.dirname, '../..')
/** A built checkout of the release to compare with. */
const baseline = process.env.RENTNERPDF_BASELINE

export const editVersions: readonly EditVersion[] = [
    version('current', current),
    ...(baseline ? [version('baseline', resolve(current, baseline))] : []),
]

/** Where `prepare.ts` writes the page and the worker of a version. */
export const editBundle = ({ name }: EditVersion): string =>
    resolve(import.meta.dirname, '../results/viewer', name)
