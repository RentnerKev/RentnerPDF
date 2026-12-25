import type { PdfPageBitmap } from './Types/protocol.types.ts'
import type { PdfPageFrame } from './Types/viewer.types.ts'

export type Cache<T> = readonly [
    read: (key: string, readOnly?: boolean) => T | undefined,
    store: (key: string, value: T, bytes: number) => boolean,
    clear: () => void,
]

// Only the viewer gets bitmaps, and it shares those of the cache.
export function copyFrame<T extends PdfPageFrame | PdfPageBitmap>(frame: T): T {
    return 'rgba' in frame ? { ...frame, rgba: frame.rgba.slice() } : frame
}

/** Closes a bitmap once all who have just received it have drawn it. */
function release(value: object | PdfPageBitmap): void {
    if ('bitmap' in value) setTimeout(() => value.bitmap.close())
}

/**
 * LRU bounded by both bytes and entry count, including empty pages. Every
 * value takes at least a byte, and a job stores only what it has not found.
 */
export function createCache<T extends object>(
    limit: number,
    maxEntries: number,
    clone?: (value: T) => T,
): Cache<T> {
    const entries = new Map<string, readonly [T, number]>()
    let bytes = 0
    function remove(key: string, [value, size]: readonly [T, number]) {
        entries.delete(key)
        bytes -= size
        release(value)
    }
    return [
        (key, readOnly = false) => {
            const entry = entries.get(key)
            if (!entry) return undefined
            entries.delete(key)
            entries.set(key, entry)
            return readOnly || !clone ? entry[0] : clone(entry[0])
        },
        (key, value, size) => {
            if (size > limit) {
                release(value)
                return false
            }
            for (const oldest of entries) {
                if (bytes + size <= limit && entries.size < maxEntries) break
                remove(...oldest)
            }
            entries.set(key, [value, size])
            bytes += size
            return true
        },
        () => {
            for (const entry of entries) remove(...entry)
        },
    ]
}
