import { describe, expect, test } from 'bun:test'
import { fileURLToPath } from 'node:url'
import {
    heldForReview,
    privilegedActions,
    readWorkflows,
    summarizeWorkflow,
} from '../../scripts/security/privileged-actions.ts'

const pin = '@' + 'a'.repeat(40)

function workflow(path: string, source: string) {
    return summarizeWorkflow(`.github/workflows/${path}`, source)
}

const readOnly = `on: pull_request
permissions:
    contents: read
jobs:
    check:
        runs-on: ubuntu-latest
        steps:
            - uses: actions/checkout${pin}
            - uses: Example/Lint-Action/sub${pin}
            - run: echo \${{ secrets.GITHUB_TOKEN }}
`

function job(extra: string) {
    return `on: push
jobs:
    job:
        runs-on: ubuntu-latest
${extra}
        steps:
            - uses: example/action${pin}
`
}

describe('privileged workflow detection', () => {
    test('a read-only workflow is not privileged and lists its actions', () => {
        expect(workflow('lint.yml', readOnly)).toEqual({
            path: '.github/workflows/lint.yml',
            privileged: false,
            actions: ['actions/checkout', 'example/lint-action'],
            calls: [],
        })
    })

    test('write permissions, environments, secrets and trusted triggers are privileged', () => {
        const sources = [
            job('        permissions:\n            id-token: write'),
            `permissions: write-all\n${job('')}`,
            job('        environment: release'),
            `${job('')}            - run: echo \${{ secrets.NPM_TOKEN }}\n`,
            job('').replace('on: push', 'on: [workflow_run]'),
            job('').replace('on: push', 'on:\n    pull_request_target:'),
        ]
        for (const source of sources) {
            expect(workflow('job.yml', source).privileged).toBe(true)
        }
        expect(workflow('job.yml', job('')).privileged).toBe(false)
    })

    test('reusable workflows run with the privileges of their callers', () => {
        const caller = workflow(
            'release.yml',
            `on: release
jobs:
    build:
        uses: ./.github/workflows/build.yml
    publish:
        needs: build
        runs-on: ubuntu-latest
        environment: npm
        steps:
            - uses: actions/checkout${pin}
`,
        )
        const build = workflow(
            'build.yml',
            `on: workflow_call
jobs:
    build:
        runs-on: ubuntu-latest
        steps:
            - uses: example/setup-tool${pin}
            - uses: github/codeql-action/init${pin}
`,
        )
        expect(caller.calls).toEqual(['.github/workflows/build.yml'])
        expect(privilegedActions([caller, build])).toEqual(
            new Set(['example/setup-tool']),
        )
        expect(privilegedActions([build])).toEqual(new Set())
    })

    test('rejects files without jobs', () => {
        expect(() => workflow('broken.yml', 'name: broken\n')).toThrow(
            'is not a workflow',
        )
    })
})

describe('Dependabot updates of privileged actions', () => {
    const held = new Set(['oven-sh/setup-bun'])

    test('holds any update that names a held action', () => {
        expect(heldForReview('oven-sh/setup-bun', held)).toBe(true)
        expect(heldForReview('actions/checkout, Oven-sh/Setup-Bun', held)).toBe(
            true,
        )
    })

    test('keeps other updates and missing names held', () => {
        expect(heldForReview('actions/checkout', held)).toBe(false)
        expect(heldForReview('react, react-dom', held)).toBe(false)
        expect(heldForReview(undefined, held)).toBe(true)
        expect(heldForReview(' , ', held)).toBe(true)
    })

    test('the repository holds the third-party actions of its privileged workflows', () => {
        const actions = privilegedActions(
            readWorkflows(
                fileURLToPath(new URL('../../workflows', import.meta.url)),
            ),
        )
        // npm-publish.yml, the Platforms build it calls, and Scorecard.
        for (const action of [
            'oven-sh/setup-bun',
            'mlugg/setup-zig',
            'ossf/scorecard-action',
        ]) {
            expect(actions.has(action)).toBe(true)
        }
        // GitHub-owned, or only in read-only workflows.
        for (const action of [
            'actions/checkout',
            'github/codeql-action',
            'zizmorcore/zizmor-action',
            'gitleaks/gitleaks-action',
        ]) {
            expect(actions.has(action)).toBe(false)
        }
    })
})
