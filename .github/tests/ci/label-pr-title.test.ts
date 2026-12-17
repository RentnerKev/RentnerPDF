import { describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { labelChanges, titleLabels } from '../../scripts/ci/label-pr-title.ts'

const event = (title: string, labels: string[], from?: string) => ({
    pull_request: {
        number: 7,
        title,
        labels: labels.map((name) => ({ name })),
    },
    ...(from === undefined ? {} : { changes: { title: { from } } }),
})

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
        expect(labelChanges(event('fix: a', ['area: core']))).toEqual({
            add: ['bug'],
            remove: [],
        })
        expect(labelChanges(event('fix: a', ['bug']))).toEqual({
            add: [],
            remove: [],
        })
    })

    test('a title edit replaces the labels of the old title and keeps others', () => {
        expect(
            labelChanges(
                event(
                    'fix: a',
                    ['enhancement', 'breaking-change', 'documentation'],
                    'feat!: a',
                ),
            ),
        ).toEqual({ add: ['bug'], remove: ['enhancement', 'breaking-change'] })
        expect(
            labelChanges(event('feat: b', ['enhancement'], 'feat: a')),
        ).toEqual({ add: [], remove: [] })
        expect(labelChanges(event('fix: a', ['bug'], 'feat: a'))).toEqual({
            add: [],
            remove: [],
        })
    })
})

describe('path labels', () => {
    const root = fileURLToPath(new URL('../../..', import.meta.url))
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
