import { expect, test } from 'bun:test'
import { performanceSection } from '../../../benchmarks/src/lib/publish-readme.ts'
import { compareReleases } from '../../../benchmarks/src/lib/release-comparison.ts'
import { isBenchmarkResults } from '../../../benchmarks/src/lib/results.ts'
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

function measurement(commit: string, version: string) {
    const libraries = ['rentnerpdf', 'rentnerpdf-wasm'].map((id) => ({
        id,
        packageName: '@rentnerkev/pdf',
        version: `${version} (local build)`,
    }))
    const records = ['s8', 's13', 's12', 's3'].flatMap((scenario) =>
        libraries.flatMap(({ id: library }) =>
            ['node', 'bun'].map((runtime) => ({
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
                        docsPerSecond: 100,
                        maxRssBytes: 1024,
                    },
                ],
                server: { drift: { p99Ms: 1 }, pdfsPerSecond: 10 },
                warm: { warm: { medianMs: 2 }, memory: { maxRssBytes: 1024 } },
            })),
        ),
    )
    return {
        libraries,
        records,
        environment: {
            commit,
            date: '2026-12-06T12:00:00Z',
            quick: false,
            cpu: 'test',
            cores: 4,
            os: 'linux',
            arch: 'x64',
            memoryBytes: 8000,
            runtimes: { bun: '1.4.5', node: '24.23.0' },
            ci: { provider: 'github-actions', runUrl },
        },
    }
}

function report() {
    const baseline = measurement(base, '1.1.0')
    const candidate = measurement(measured, '1.2.0')
    if (!isBenchmarkResults(baseline) || !isBenchmarkResults(candidate))
        throw new Error('Invalid test fixture')
    const raw = [{ baseline, candidate }]
    const performance = performanceSection(compareReleases(raw), {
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
        raw,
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
    const { raw, readme } = report()
    const result = releaseBenchmarks(
        raw,
        readme,
        repository,
        'v1.2.0',
        'v1.1.0',
        base,
    )
    expect(result.measured).toBe(measured)
    expect(result.runId).toBe('123')
    expect(result.text).toContain('Focus area')
    expect(result.text).toContain('v1.1.0')
    expect(result.text).toContain('v1.2.0')
    expect(result.text).toContain(
        `${repository}/blob/v1.2.0/docs/benchmarks.md`,
    )
    expect(result.text).toContain(runUrl)
    expect(result.text).not.toContain('## Next')
    expect(() =>
        releaseBenchmarks(
            raw,
            readme.replace('100.0 docs/s', '200.0 docs/s'),
            repository,
            'v1.2.0',
            'v1.1.0',
            base,
        ),
    ).toThrow('README')
})

test('rejects legacy results, stale tags, a mismatched baseline, an unrelated run and a different runner', () => {
    const { baseline, candidate, raw, readme } = report()
    const check = (
        data: unknown,
        tag = 'v1.2.0',
        previous = 'v1.1.0',
        revision = base,
    ) => releaseBenchmarks(data, readme, repository, tag, previous, revision)
    expect(() => check([baseline, candidate])).toThrow('baseline and candidate')
    expect(() => check(raw, 'v1.3.0')).toThrow('release range')
    expect(() => check(raw, 'v1.2.0', 'v1.0.0')).toThrow('release range')
    expect(() => check(raw, 'v1.2.0', 'v1.1.0', head)).toThrow('release range')
    expect(() =>
        check([
            {
                baseline,
                candidate: {
                    ...candidate,
                    environment: { ...candidate.environment, cpu: 'different' },
                },
            },
        ]),
    ).toThrow('same runner')
    const elsewhere = (side: typeof baseline) => ({
        ...side,
        environment: {
            ...side.environment,
            ci: {
                provider: 'github-actions',
                runUrl: 'https://example.com/actions/runs/123',
            },
        },
    })
    expect(() =>
        check([
            { baseline: elsewhere(baseline), candidate: elsewhere(candidate) },
        ]),
    ).toThrow('official')
})

test('binds benchmark provenance to the measured revision and the successful official workflow', () => {
    const run = {
        path: '.github/workflows/benchmark-report.yml',
        conclusion: 'success',
        head_sha: measured,
        repository: { full_name: 'RentnerKev/RentnerPDF' },
    }
    expect(() =>
        verifyMeasuredRun(run, 'RentnerKev/RentnerPDF', measured),
    ).not.toThrow()
    for (const changed of [
        { ...run, head_sha: head },
        { ...run, conclusion: 'failure' },
        { ...run, path: '.github/workflows/notes.yml' },
        { ...run, repository: { full_name: 'Other/Fork' } },
    ]) {
        expect(() =>
            verifyMeasuredRun(changed, 'RentnerKev/RentnerPDF', measured),
        ).toThrow('benchmark workflow')
    }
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
