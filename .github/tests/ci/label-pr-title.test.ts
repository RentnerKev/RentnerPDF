import { describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import {
    automationLabels,
    labelChanges,
    pullRequestQuery,
    titleLabels,
} from '../../scripts/ci/label-pr-title.ts'

const root = fileURLToPath(new URL('../../..', import.meta.url))

function pullRequest(title: string, labels: string[]) {
    return {
        title,
        labels: labels.map((name) => ({ name })),
    }
}

function labeled(name: string, login: string) {
    return {
        event: 'labeled',
        actor: { login },
        label: { name },
    }
}

function forkQuery(login: string, branch: string) {
    return pullRequestQuery({
        workflow_run: {
            head_branch: branch,
            head_repository: { owner: { login } },
        },
    })
}

function workflow(name: string) {
    return Bun.YAML.parse(
        readFileSync(`${root}/.github/workflows/${name}`, 'utf8'),
    ) as {
        name: string
        on: Record<string, { workflows?: string[]; types?: string[] }>
        jobs: Record<
            string,
            { steps: { uses?: string; with?: Record<string, unknown> }[] }
        >
    }
}

describe('title labels', () => {
    test('follow the commit type and the breaking marker', () => {
        expect(titleLabels('feat: add a viewer')).toEqual(['enhancement'])
        expect(titleLabels('fix(table): keep headers')).toEqual(['bug'])
        expect(titleLabels('refactor!: drop the old API')).toEqual([
            'refactoring',
            'breaking-change',
        ])
        expect(titleLabels('chore!: require Node.js 24')).toEqual([
            'breaking-change',
        ])
        expect(titleLabels('chore: tidy up')).toEqual([])
        expect(titleLabels('Add a viewer')).toEqual([])
    })

    test('are added once', () => {
        expect(labelChanges(pullRequest('fix: a', ['area: core']))).toEqual({
            add: ['bug'],
            stale: [],
        })
        expect(labelChanges(pullRequest('fix: a', ['bug']))).toEqual({
            add: [],
            stale: [],
        })
    })

    test('a title edit makes only the title labels of the old title stale', () => {
        expect(
            labelChanges(
                pullRequest('fix: a', [
                    'enhancement',
                    'breaking-change',
                    'area: core',
                    'ci',
                    'security',
                ]),
            ),
        ).toEqual({ add: ['bug'], stale: ['enhancement', 'breaking-change'] })
        expect(labelChanges(pullRequest('Add a viewer', ['bug']))).toEqual({
            add: [],
            stale: ['bug'],
        })
    })

    test('stale labels are removed only when the workflow added them last', () => {
        const automation = 'github-actions[bot]'
        const events = [
            labeled('enhancement', automation),
            labeled('dependencies', 'dependabot[bot]'),
            labeled('documentation', automation),
            { event: 'unlabeled', label: { name: 'documentation' } },
            labeled('documentation', 'maintainer'),
            { event: 'labeled', actor: null, label: { name: 'performance' } },
            { event: 'renamed', actor: { login: automation } },
        ]
        expect(
            automationLabels(
                [
                    'enhancement',
                    'dependencies',
                    'documentation',
                    'performance',
                    'bug',
                ],
                events,
            ),
        ).toEqual(['enhancement'])
    })
})

describe('pull request lookup', () => {
    test('finds the open pull request of a fork branch', () => {
        expect(forkQuery('contributor', 'fix/table')).toBe(
            'pulls?state=open&base=main&head=contributor%3Afix%2Ftable',
        )
    })

    test('a branch name cannot change the request', () => {
        // gh api replaces placeholders such as {branch} in an endpoint.
        const value = forkQuery('contributor', 'a&state=all#{branch}').split(
            'head=',
        )[1]
        expect(value).toBe('contributor%3Aa%26state%3Dall%23%7Bbranch%7D')
    })
})

describe('workflow', () => {
    test('starts after PR Title, because GitHub blocks pull_request_target', () => {
        const title = workflow('pr-title.yml')
        expect(workflow('pr-labels.yml').on).toEqual({
            workflow_run: { workflows: [title.name], types: ['completed'] },
        })
        expect(title.on.pull_request?.types).toEqual(
            expect.arrayContaining([
                'opened',
                'edited',
                'reopened',
                'synchronize',
            ]),
        )
    })

    test('checks out main only', () => {
        const checkouts = Object.values(workflow('pr-labels.yml').jobs)
            .flatMap((job) => job.steps)
            .filter((step) => step.uses?.startsWith('actions/checkout@'))
        expect(checkouts.map((step) => step.with)).toEqual([
            { ref: 'main', 'persist-credentials': false },
        ])
    })
})

describe('path labels', () => {
    const rules = Bun.YAML.parse(
        readFileSync(`${root}/.github/labeler.yml`, 'utf8'),
    ) as Record<
        string,
        {
            'changed-files': { 'any-glob-to-any-file': string | string[] }[]
        }[]
    >

    test('every pattern matches a file in the repository', () => {
        for (const entries of Object.values(rules)) {
            const patterns = entries
                .flatMap((entry) => entry['changed-files'])
                .flatMap((rule) => rule['any-glob-to-any-file'])
            for (const pattern of patterns) {
                const files = new Bun.Glob(pattern).scanSync({
                    cwd: root,
                    dot: true,
                })
                expect([pattern, files.next().done]).toEqual([pattern, false])
            }
        }
    })

    test('labels with a maintainer decision behind them stay manual', () => {
        for (const label of [
            'benchmark-report',
            'performance-regression-accepted',
            'security',
        ]) {
            expect(rules).not.toHaveProperty([label])
        }
    })
})
