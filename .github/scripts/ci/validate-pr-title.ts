import {
    isMain,
    requiredEnv,
    containsControlCharacters,
} from '../lib/runtime.ts'

// Includes the established deps type used by Dependabot and cliff.toml.
const commitTypes = [
    'feat',
    'fix',
    'docs',
    'refactor',
    'test',
    'chore',
    'perf',
    'build',
    'ci',
    'style',
    'revert',
    'deps',
] as const
export type CommitType = (typeof commitTypes)[number]
const pattern = new RegExp(
    `^(${commitTypes.join('|')})(?:\\([a-z0-9][a-z0-9._/-]*\\))?(!?): \\S.*$`,
)

/** The type and breaking marker of a valid title. */
export function parsePrTitle(
    title: string,
): { type: CommitType; breaking: boolean } | undefined {
    if (containsControlCharacters(title)) return undefined
    const match = pattern.exec(title)
    const type = commitTypes.find((name) => name === match?.[1])
    return type && { type, breaking: match?.[2] === '!' }
}

export function validPrTitle(title: string): boolean {
    return parsePrTitle(title) !== undefined
}

if (isMain(import.meta.url) && !validPrTitle(requiredEnv('EVENT_PR_TITLE')))
    throw new Error(
        'PR title must use a Conventional Commit type and a nonempty description',
    )
