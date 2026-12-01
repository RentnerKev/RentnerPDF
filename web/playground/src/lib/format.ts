/** A byte count for people: `812 B`, `41.2 KiB`, `1.3 MiB`. */
export function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KiB`
    return `${(bytes / 1024 / 1024).toFixed(1)} MiB`
}

/** A duration in milliseconds: `84 ms`, `1.25 s`. */
export function formatDuration(milliseconds: number): string {
    return milliseconds < 1000
        ? `${Math.round(milliseconds)} ms`
        : `${(milliseconds / 1000).toFixed(2)} s`
}
