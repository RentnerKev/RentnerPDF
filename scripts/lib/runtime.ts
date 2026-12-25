import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

export function isMain(url: string): boolean {
    const entry = process.argv[1]
    return !!entry && resolve(entry) === fileURLToPath(url)
}

export function isRecord(value: unknown): value is Record<string, unknown> {
    return typeof value === 'object' && value !== null && !Array.isArray(value)
}

export function parseJson<T>(
    text: string,
    validate: (value: unknown) => value is T,
): T {
    const value: unknown = JSON.parse(text)
    if (!validate(value)) throw new Error('Unexpected data shape')
    return value
}
