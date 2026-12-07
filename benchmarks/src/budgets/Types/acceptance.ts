// Shared with .github/scripts/ci/performance-acceptance.ts, which writes the
// acceptance file: keep this module free of imports.

/** Accepted regressions: a maintainer's label plus a line per budget. */
export interface Acceptance {
    /** The acceptance label is on the pull request. */
    readonly label: boolean
    /** Budget id to the justification from the PR body. */
    readonly justifications: Readonly<Record<string, string>>
}
