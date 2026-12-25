import { expect, test } from 'bun:test'
import { pinnedActions } from '../../scripts/ci/validate-workflow-policy.ts'

function workflow(step: string): string {
    return `jobs:\n  check:\n    runs-on: ubuntu-latest\n    steps:\n      - ${step}\n`
}

test('keeps remote action SHA pinning after retiring duplicate updater configuration', () => {
    const sha = 'a'.repeat(40)
    for (const source of [
        workflow(`uses: actions/checkout@${sha} # v7`),
        workflow(`uses: 'github/codeql-action/init@${sha}'`),
        workflow(`{ uses: actions/checkout@${sha} }`),
        workflow(`"uses": actions/checkout@${sha}`),
        workflow('uses: ./.github/actions/local'),
        `jobs:\n  check:\n    uses: "owner/repo/.github/workflows/ci.yml@${sha}"\n`,
        workflow(`run: 'echo "uses: actions/checkout@v7"'`),
    ])
        expect(pinnedActions(source)).toBe(true)
    for (const source of [
        workflow('uses: actions/checkout@v7'),
        workflow('uses: actions/checkout@main'),
        workflow(`uses: actions/checkout@${sha.slice(0, 7)}`),
        workflow('{ uses: actions/checkout@v7 }'),
        workflow('"uses": actions/checkout@v7'),
        workflow('uses: ${{ inputs.action }}'),
        `jobs:\n  check:\n    uses: owner/repo/.github/workflows/ci.yml@main\n`,
        'jobs: null',
        'jobs:\n  check:\n    steps: invalid',
    ])
        expect(pinnedActions(source)).toBe(false)
})
