// The figures of a render for people. Each value is rounded before its
// unit is chosen, so rounding never shows a value at the next unit's
// boundary, such as `1024.0 KiB` or `1000 ms`.

/** A byte count: `812 B`, `41.2 KiB`, `1.3 MiB`. */
export function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`
    const kibibytes = (bytes / 1024).toFixed(1)
    if (Number(kibibytes) < 1024) return `${kibibytes} KiB`
    return `${(bytes / 1024 / 1024).toFixed(1)} MiB`
}

/** A duration in milliseconds: `84 ms`, `1.25 s`. */
export function formatDuration(milliseconds: number): string {
    const rounded = Math.round(milliseconds)
    return rounded < 1000
        ? `${rounded} ms`
        : `${(milliseconds / 1000).toFixed(2)} s`
}
