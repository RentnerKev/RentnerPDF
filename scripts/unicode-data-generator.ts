import { createHash } from 'node:crypto'
import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

// The shared steps of the generators of the committed Unicode and ICU4X
// data: `--check` compares instead of writing, and every source must match
// its pinned SHA-256 checksum. Callers keep their own messages.

/** Whether `--check` was passed; fails with the usage on other arguments. */
export function checkMode(script: string): boolean {
    const args = Bun.argv.slice(2)
    if (args.length > 1 || (args.length === 1 && args[0] !== '--check'))
        throw new Error(`Usage: bun --no-env-file scripts/${script} [--check]`)
    return args[0] === '--check'
}

/**
 * The bytes of `name` in `directory`; fails with `mismatch` unless their
 * SHA-256 checksum is `checksum`.
 */
export function readChecksummed(
    directory: string,
    name: string,
    checksum: string,
    mismatch: string,
): Buffer {
    const bytes = readFileSync(join(directory, name))
    if (createHash('sha256').update(bytes).digest('hex') !== checksum)
        throw new Error(mismatch)
    return bytes
}

/**
 * Writes the generated `text`, or with `check` fails with `mismatch` when
 * the committed file differs from it (ignoring CRLF line endings).
 */
export function writeOrCheck(
    output: URL,
    text: string,
    check: boolean,
    mismatch: string,
): void {
    if (check) {
        if (readFileSync(output, 'utf8').replace(/\r\n/g, '\n') !== text)
            throw new Error(mismatch)
    } else {
        writeFileSync(output, text)
    }
}
