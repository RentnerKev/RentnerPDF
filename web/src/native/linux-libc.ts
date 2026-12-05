type LibcReport = { header?: { glibcVersionRuntime?: string } }

export function linuxUsesMusl(
    readFile: (path: string) => string,
    getReport: () => LibcReport | undefined,
): boolean {
    let maps = ''
    try {
        maps = readFile('/proc/self/maps')
    } catch {
        // procfs can be absent or unavailable in a restricted environment.
    }
    const mappedMusl =
        /\/(?:libc\.musl-[\w-]+|ld-musl-[\w-]+)\.so\.1(?: \(deleted\))?$/m.test(
            maps,
        )
    const mappedGlibc =
        /\/(?:libc\.so\.6|libc-[\d.]+\.so|ld-linux-[\w-]+\.so\.\d+)(?: \(deleted\))?$/m.test(
            maps,
        )
    if (mappedMusl !== mappedGlibc) return mappedMusl

    let ldd: string | undefined
    try {
        ldd = readFile('/usr/bin/ldd')
    } catch {
        // The runtime report can still identify glibc when ldd is absent.
    }
    const lddMusl = ldd?.includes('musl') ?? false
    const lddGlibc =
        ldd !== undefined &&
        /\bGNU (?:C Library|libc)\b|\/ld-linux-[\w-]+\.so\.\d+/.test(ldd)
    if (!mappedMusl && lddMusl !== lddGlibc) return lddMusl

    const report = getReport()
    if (report?.header?.glibcVersionRuntime !== undefined) return false
    return ldd === undefined || lddMusl
}

export function isMusl(): boolean {
    const files = process.getBuiltinModule('fs')
    return linuxUsesMusl(
        (path) => files.readFileSync(path, 'utf8'),
        () => process.report?.getReport(),
    )
}
