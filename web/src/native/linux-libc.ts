type LibcReport = { header?: { glibcVersionRuntime?: string } }

export function linuxUsesMusl(
    readFile: (
        path: string,
        encoding: 'utf8',
    ) => string = process.getBuiltinModule('fs').readFileSync,
    getReport: () => LibcReport | undefined = () => process.report?.getReport(),
): boolean {
    let mappedMusl = false
    try {
        const maps = readFile('/proc/self/maps', 'utf8')
        mappedMusl =
            /\/(?:libc\.musl-[\w-]+|ld-musl-[\w-]+)\.so\.1(?: \(deleted\))?$/m.test(
                maps,
            )
        const mappedGlibc =
            /\/(?:libc\.so\.6|libc-[\d.]+\.so|ld-linux-[\w-]+\.so\.\d+)(?: \(deleted\))?$/m.test(
                maps,
            )
        if (mappedMusl !== mappedGlibc) return mappedMusl
    } catch {
        // procfs can be absent or unavailable in a restricted environment.
    }

    try {
        const ldd = readFile('/usr/bin/ldd', 'utf8')
        if (!ldd.includes('musl')) return false
        if (
            !mappedMusl &&
            !/\bGNU (?:C Library|libc)\b|\/ld-linux-[\w-]+\.so\.\d+/.test(ldd)
        )
            return true
    } catch {
        // The runtime report can still identify glibc when ldd is absent.
    }
    return getReport()?.header?.glibcVersionRuntime === undefined
}
