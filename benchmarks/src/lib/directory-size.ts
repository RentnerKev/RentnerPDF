import type { Dirent } from 'node:fs'
import { lstat, readdir } from 'node:fs/promises'
import { join } from 'node:path'

/** Counts the bytes of included entries without following symbolic links. */
export const directorySize = async (
    directory: string,
    include: (path: string, entry: Dirent) => boolean = () => true,
): Promise<number> => {
    const entries = await readdir(directory, { withFileTypes: true })
    const sizes = await Promise.all(
        entries.map(async (entry) => {
            const path = join(directory, entry.name)
            if (!include(path, entry)) return 0
            return entry.isDirectory()
                ? directorySize(path, include)
                : (await lstat(path)).size
        }),
    )
    return sizes.reduce((sum, size) => sum + size, 0)
}
