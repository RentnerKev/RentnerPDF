// Line numbers of marked source lines, for tests that check JSX sources.
import { readFileSync } from 'node:fs'

/** The 1-based number of the first line of `file` that contains `marker`. */
export function lineOf(file: string, marker: string): number {
    return (
        readFileSync(file, 'utf8')
            .split(/\r?\n/)
            .findIndex((line) => line.includes(marker)) + 1
    )
}
