import { isAbsolute, relative, sep } from 'node:path'

/**
 * Whether a path stays inside a directory, including the directory itself.
 * The portable check also rejects a parent segment written with a backslash.
 */
export const isInside = (
    directory: string,
    path: string,
    separators: 'native' | 'portable' = 'native',
): boolean => {
    const local = relative(directory, path)
    return (
        local !== '..' &&
        !local.startsWith(`..${sep}`) &&
        !(separators === 'portable' && local.startsWith('..\\')) &&
        !isAbsolute(local)
    )
}
