import { expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { performanceSection } from '../../../benchmarks/src/lib/publish-readme.ts'
import {
    comparePublishedReleases,
    compareReleases,
} from '../../../benchmarks/src/lib/release-comparison.ts'
import { isBenchmarkResults } from '../../../benchmarks/src/lib/results.ts'
import type { BenchmarkResults } from '../../../benchmarks/src/measure/Types/result.types.ts'
import benchmarkManifest from '../../../benchmarks/package.json' with { type: 'json' }
import { command } from '../../scripts/lib/runtime.ts'
import {
    contributors,
    releaseBenchmarks,
    releaseHighlights,
    releaseNotes,
    verifyMeasuredRun,
} from '../../scripts/release/notes.ts'

const repository = 'https://github.com/RentnerKev/RentnerPDF'
const base = 'a'.repeat(40)
const measured = 'b'.repeat(40)
const head = 'c'.repeat(40)
const runUrl = `${repository}/actions/runs/123`

function measurement(
    commit: string,
    version?: string,
    scenarios = ['s8', 's13', 's12', 's3'],
): BenchmarkResults {
    const libraries =
        version === undefined
            ? [
                  {
                      id: 'pdfmake',
                      packageName: 'pdfmake',
                      version: benchmarkManifest.dependencies.pdfmake,
                  },
                  {
                      id: 'react-pdf',
                      packageName: '@react-pdf/renderer',
                      version:
                          benchmarkManifest.dependencies['@react-pdf/renderer'],
                  },
              ]
            : ['rentnerpdf', 'rentnerpdf-wasm'].map((id) => ({
                  id,
                  packageName: '@rentnerkev/pdf',
                  version: `${version} (local build)`,
              }))
    const runtimes = version === undefined ? ['node'] : ['node', 'bun']
    const records = scenarios.flatMap((scenario) =>
        libraries.flatMap(({ id: library }) =>
            runtimes.map((runtime) => {
                if (version === undefined && scenario === 's12')
                    return {
                        scenario,
                        library,
                        runtime,
                        unsupported: 'No equivalent running totals adapter',
                    }
                return {
                    scenario,
                    library,
                    runtime,
                    gate: {
                        passed: true,
                        checks: [{ required: true, status: 'passed' }],
                    },
                    mass: [
                        {
                            documents: 10_000,
                            workers: 4,
                            parallelism:
                                library === 'rentnerpdf' ? 'async' : 'workers',
                            docsPerSecond:
                                library === 'pdfmake'
                                    ? 71
                                    : library === 'react-pdf'
                                      ? 42
                                      : 100,
                            maxRssBytes: 1024,
                        },
                    ],
                    server: {
                        server: runtime === 'node' ? 'node:http' : 'Bun.serve',
                        concurrency: 8,
                        drift: { p99Ms: 1 },
                        pdfsPerSecond: 10,
                    },
                    warm: {
                        warm: { medianMs: 2 },
                        memory: { maxRssBytes: 1024 },
                    },
                }
            }),
        ),
    )
    const result = {
        libraries,
        records,
        environment: {
            commit,
            date: '2026-12-06T12:00:00Z',
            quick: false,
            cpu: commit === base ? 'published runner' : 'candidate runner',
            cores: 4,
            os: 'linux',
            arch: 'x64',
            memoryBytes: 8000,
            runtimes: { bun: '1.4.5', node: '24.23.0' },
            ci: {
                provider: 'github-actions',
                runUrl:
                    commit === base ? `${repository}/actions/runs/100` : runUrl,
            },
        },
    }
    if (!isBenchmarkResults(result)) throw new Error('Invalid test fixture')
    return result
}

function report() {
    const baseline = measurement(base, '1.1.0')
    const candidate = measurement(measured, '1.2.0')
    const published = [
        { candidate: baseline },
        { candidate: measurement(base, '1.1.0', ['s1']) },
    ]
    const comparison = comparePublishedReleases(published, [
        candidate,
        measurement(measured, '1.2.0', ['s1']),
    ])
    const performance = performanceSection(comparison, {
        repository,
        report: 'docs/benchmarks.md',
    })
    const formatted = command(
        process.execPath,
        ['--no-env-file', 'fmt', '--no-script', '--stdin-filepath=README.md'],
        performance,
    )
    return {
        baseline,
        candidate,
        published,
        raw: comparison.groups,
        readme: `# Example\n\n${formatted}\n\n## Next\n\nDetails.\n`,
    }
}

test('copies exactly the selected release highlights, including Markdown links and wrapped bullets', () => {
    const markdown = [
        '# Changelog',
        '```',
        '## v1.2.0',
        '### Highlights',
        '- Example only',
        '```',
        '## v1.2.0',
        '',
        '### Highlights',
        '',
        '- **Rendering**',
        '  on both engines.',
        '- [Import](https://example.com)',
        '',
        '### Fixes',
        '- Other changes',
        '## v1.1.0',
        '### Highlights',
        '- Older release',
    ].join('\r\n')
    expect(releaseHighlights(markdown, 'v1.2.0')).toBe(
        '- **Rendering**\n  on both engines.\n- [Import](https://example.com)',
    )
    expect(() => releaseHighlights(markdown, 'v1.3.0')).toThrow('Missing')
    expect(() =>
        releaseHighlights(markdown + '\n## v1.2.0\n', 'v1.2.0'),
    ).toThrow('Duplicate')
    expect(() =>
        releaseHighlights('## v1.2.0\n### Highlights\nNo bullets.', 'v1.2.0'),
    ).toThrow('bullets')
})

test('uses the committed README comparison and rewrites its report link for the release page', () => {
    const { raw, readme, published } = report()
    const result = releaseBenchmarks(
        raw,
        readme,
        repository,
        'v1.2.0',
        'v1.1.0',
        published,
        base,
    )
    expect(result.measured).toBe(measured)
    expect(result.runId).toBe('123')
    expect(result.text).toContain('Focus area')
    expect(result.text).toMatch(
        /\|\s*Focus area\s*\|\s*RentnerPDF v1\.1\.0\s*\|\s*RentnerPDF v1\.2\.0\s*\|\s*Change across runs\s*\|\s*pdfmake\s*\|\s*React-PDF\s*\|/,
    )
    const batch = result.text
        .split('\n')
        .find((line) => line.includes('10,000 invoices'))
    expect(batch).toContain('89 docs/s, 1.30 GiB')
    expect(batch).toContain('74 docs/s, 7.37 GiB')
    const statement = result.text
        .split('\n')
        .find((line) => line.includes('500-page statement'))
    expect(statement?.match(/not supported|unsupported/gi)).toHaveLength(2)
    expect(result.text).toContain(
        `${repository}/blob/v1.2.0/docs/benchmarks.md`,
    )
    expect(result.text).toContain(runUrl)
    expect(result.text).not.toContain('## Next')
    expect(() =>
        releaseBenchmarks(
            raw,
            readme.replace('89 docs/s', '71.0 docs/s'),
            repository,
            'v1.2.0',
            'v1.1.0',
            published,
            base,
        ),
    ).toThrow('README')
})

test('rejects changed published measurements, stale tags and unrelated candidate runs', () => {
    const { baseline, candidate, published, raw, readme } = report()
    function check(data: unknown, tag = 'v1.2.0', previous = 'v1.1.0') {
        return releaseBenchmarks(
            data,
            readme,
            repository,
            tag,
            previous,
            published,
            base,
        )
    }
    expect(() => check([baseline, candidate])).toThrow('baseline and candidate')
    expect(() => check(raw, 'v1.3.0')).toThrow('release range')
    expect(() => check(raw, 'v1.2.0', 'v1.0.0')).toThrow('release range')
    const [first, ...others] = raw
    if (!first) throw new Error('Missing archived measurement pair')
    expect(() =>
        check([
            {
                ...first,
                baseline: {
                    ...first.baseline,
                    environment: {
                        ...first.baseline.environment,
                        cpu: 'a new measurement of the same version',
                    },
                },
            },
            ...others,
        ]),
    ).toThrow('preserve the published baseline')
    function elsewhere(side: typeof baseline) {
        return {
            ...side,
            environment: {
                ...side.environment,
                ci: {
                    provider: 'github-actions',
                    runUrl: 'https://example.com/actions/runs/123',
                },
            },
        }
    }
    expect(() =>
        check(
            raw.map((group) => ({
                baseline: group.baseline,
                candidate: elsewhere(group.candidate),
            })),
        ),
    ).toThrow('official')
})

test('rejects fresh competitor measurements in a release archive', () => {
    const { published, raw, readme } = report()
    const references = measurement(measured)
    const [first, ...others] = raw
    if (!first) throw new Error('Missing archived measurement pair')
    function check(group: unknown) {
        return releaseBenchmarks(
            [group, ...others],
            readme,
            repository,
            'v1.2.0',
            'v1.1.0',
            published,
            base,
        )
    }
    expect(() => check({ ...first, comparison: references })).toThrow(
        'preserve the published baseline',
    )
    expect(() =>
        check({
            ...first,
            candidate: {
                ...first.candidate,
                libraries: first.candidate.libraries.concat(
                    references.libraries,
                ),
                records: first.candidate.records.concat(references.records),
            },
        }),
    ).toThrow('must measure only RentnerPDF')
})

function onCandidateRunner(result: BenchmarkResults): BenchmarkResults {
    return {
        ...result,
        environment: {
            ...result.environment,
            cpu: 'candidate runner',
            ci: { provider: 'github-actions', runUrl },
        },
    }
}

test('verifies same-run archives against the predecessor tag and their own runner', () => {
    const comparison = compareReleases([
        {
            baseline: onCandidateRunner(measurement(base, '1.1.0')),
            candidate: measurement(measured, '1.2.0'),
            comparison: measurement(measured),
        },
    ])
    const performance = command(
        process.execPath,
        ['--no-env-file', 'fmt', '--no-script', '--stdin-filepath=README.md'],
        performanceSection(comparison, {
            repository,
            report: 'docs/benchmarks.md',
        }),
    )
    const readme = `# Example\n\n${performance}\n`
    const raw = comparison.groups
    function check(data: unknown, previousCommit = base) {
        return releaseBenchmarks(
            data,
            readme,
            repository,
            'v1.2.0',
            'v1.1.0',
            [],
            previousCommit,
        )
    }
    const result = check(raw)
    expect(result.measured).toBe(measured)
    expect(result.runId).toBe('123')
    expect(result.text).toMatch(
        /\|\s*Focus area\s*\|\s*RentnerPDF v1\.1\.0\s*\|\s*RentnerPDF v1\.2\.0\s*\|\s*Change\s*\|\s*pdfmake\s*\|\s*React-PDF\s*\|/,
    )
    expect(result.text).toContain('use the same runner and Node.js version')
    expect(() => check(raw, head)).toThrow('published predecessor tag')
    const [group] = raw
    if (!group) throw new Error('Missing paired measurement group')
    expect(() =>
        check([
            {
                ...group,
                baseline: {
                    ...group.baseline,
                    environment: {
                        ...group.baseline.environment,
                        cpu: 'another runner',
                    },
                },
            },
        ]),
    ).toThrow('same runner')
})

test('binds benchmark provenance to the measured revision and the successful official workflow', () => {
    const run = {
        path: '.github/workflows/benchmark-report.yml',
        event: 'pull_request',
        conclusion: 'success',
        head_sha: measured,
        repository: { full_name: 'RentnerKev/RentnerPDF' },
        head_repository: { full_name: 'RentnerKev/RentnerPDF' },
    }
    expect(() =>
        verifyMeasuredRun(run, 'RentnerKev/RentnerPDF', measured),
    ).not.toThrow()
    for (const changed of [
        { ...run, head_sha: head },
        { ...run, conclusion: 'failure' },
        { ...run, path: '.github/workflows/notes.yml' },
        { ...run, repository: { full_name: 'Other/Fork' } },
        // A labeled pull request from a fork runs the fork's harness.
        { ...run, head_repository: { full_name: 'Other/Fork' } },
        { ...run, head_repository: undefined },
    ]) {
        expect(() =>
            verifyMeasuredRun(changed, 'RentnerKev/RentnerPDF', measured),
        ).toThrow('benchmark workflow')
    }
})

test('measures the commit that GitHub records as the benchmark run head_sha', () => {
    // On a pull request, GITHUB_SHA and the default checkout are GitHub's
    // temporary merge commit, while the run's head_sha is the pull request
    // head. The release notes compare that head_sha with the measured commit.
    const workflow = Bun.YAML.parse(
        readFileSync(
            new URL('../../workflows/benchmark-report.yml', import.meta.url),
            'utf8',
        ),
    ) as {
        env: Record<string, unknown>
        jobs: Record<
            string,
            {
                steps: {
                    id?: string
                    uses?: string
                    run?: string
                    with?: Record<string, unknown>
                }[]
            }
        >
    }
    expect(workflow.env.CANDIDATE_SHA).toBe(
        '${{ github.event.pull_request.head.sha || github.sha }}',
    )
    const checkouts = Object.values(workflow.jobs).flatMap(({ steps }) =>
        steps.filter(({ uses }) => uses?.startsWith('actions/checkout@')),
    )
    expect(checkouts).toHaveLength(5)
    for (const step of checkouts)
        expect(step.with?.ref).toBe('${{ env.CANDIDATE_SHA }}')
    const resolve = workflow.jobs.select?.steps.find(
        ({ id }) => id === 'revisions',
    )?.run
    expect(resolve).toContain('"$candidate_sha" == "$CANDIDATE_SHA"')
    expect(resolve).not.toContain('GITHUB_SHA')
})

const person = { type: 'User', login: 'example-user', id: 123 }
const bot = { type: 'Bot', login: 'dependabot[bot]', id: 456 }
const page = { status: 'ahead', base, mergeBase: base, total: 3 }

test('credits distinct mapped GitHub accounts across every page and separates dependency automation', () => {
    const pages = [
        { ...page, commits: [{ sha: measured, author: person }] },
        {
            ...page,
            commits: [
                { sha: 'd'.repeat(40), author: person },
                { sha: head, author: bot },
            ],
        },
    ]
    const result = contributors(pages, base, head)
    expect(result.match(/<img /g)).toHaveLength(1)
    expect(result).toContain('https://avatars.githubusercontent.com/u/123?s=80')
    expect(result).toContain('Dependency updates by [Dependabot]')
    expect(result).not.toContain('[bot]')
    expect(() => contributors(pages.slice(0, 1), base, head)).toThrow(
        'Incomplete',
    )
    expect(() => contributors([...pages, pages[0]], base, head)).toThrow(
        'duplicate',
    )
    expect(() => contributors(pages, head, base)).toThrow('release range')
})

test('uses the published layout, exact tagged links, and no fabricated identities', () => {
    expect(
        contributors(
            [{ ...page, total: 1, commits: [{ sha: head, author: null }] }],
            base,
            head,
        ),
    ).toBe('')
    const markdown = releaseNotes(
        repository,
        'v1.2.0',
        'v1.1.0',
        '- First',
        '| Focus area |',
        '## Contributor\n\nAvatar',
    )
    expect(
        markdown.startsWith(
            `![RentnerPDF release banner](${repository}/releases/download/v1.2.0/release-banner.png)`,
        ),
    ).toBe(true)
    expect(markdown.match(/^## .+$/gm)).toEqual([
        '## ✨ Highlights',
        '## ⚡ Benchmarks',
        '## 📦 Install or update',
        '## Contributor',
    ])
    expect(markdown).toContain('bun install @rentnerkev/pdf')
    expect(markdown).toContain('bun update @rentnerkev/pdf')
    expect(markdown).toContain(`${repository}/compare/v1.1.0...v1.2.0`)
    expect(markdown).toContain(
        `${repository}/blob/v1.2.0/README.md#quick-start`,
    )
    expect(markdown).toContain(
        `${repository}/blob/v1.2.0/.github/AUTOMATION.md#verify-release-signatures`,
    )
})

test('renders notes on a pull request only when it prepares an unreleased version', () => {
    // After a release, main moves on from the measured candidate, so a pull
    // request that only changes the release-note script cannot render the
    // published version's notes. A release pull request bumps the version.
    const workflow = Bun.YAML.parse(
        readFileSync(
            new URL('../../workflows/release-notes.yml', import.meta.url),
            'utf8',
        ),
    ) as {
        jobs: {
            notes: {
                steps: {
                    id?: string
                    name?: string
                    if?: string
                    run?: string
                }[]
            }
        }
    }
    const steps = workflow.jobs.notes.steps
    function index(name: string) {
        return steps.findIndex((step) => step.name === name)
    }
    const check = steps.findIndex((step) => step.id === 'release')
    expect(check).toBeGreaterThan(index('Test release note preparation'))
    expect(steps[check]?.run).toContain('refs/tags/v$version^{commit}')
    for (const name of [
        'Render the release notes',
        'Upload the release title, Markdown and banner',
    ]) {
        expect(index(name)).toBeGreaterThan(check)
        expect(steps[index(name)]?.if).toBe(
            "github.event_name != 'pull_request' || steps.release.outputs.unreleased == 'true'",
        )
    }
    // Every such pull request still tests the script.
    expect(steps[index('Test release note preparation')]?.if).toBeUndefined()
})
