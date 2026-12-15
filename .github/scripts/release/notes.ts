import { execFileSync } from 'node:child_process'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { isDeepStrictEqual } from 'node:util'
import {
    performanceSection,
    replacePerformance,
} from '../../../benchmarks/src/lib/publish-readme.ts'
import {
    comparePublishedReleases,
    compareReleases,
} from '../../../benchmarks/src/lib/release-comparison.ts'
import { isBenchmarkResults } from '../../../benchmarks/src/lib/results.ts'
import { previousStableTag } from '../ci/benchmark-baseline.ts'
import { repositoryPolicy } from '../lib/repository.ts'
import {
    api,
    command,
    isMain,
    isRecord,
    positiveInteger,
    requiredEnv,
} from '../lib/runtime.ts'
import { isPackageIdentity } from './releaseValidation.ts'

const sha = /^[a-f0-9]{40}$/
const banner = '.github/assets/release-banners/new-release-banner.png'

/** Finds one heading outside fenced code blocks and stops at the next sibling. */
function section(markdown: string, level: number, title: string): string {
    let start: number | undefined
    let end: number | undefined
    let fence = ''
    for (const match of markdown.matchAll(
        /^ {0,3}(?:(`{3,}|~{3,})([^\r\n]*)|(#{1,6})[ \t]+([^\r\n]+))/gm,
    )) {
        const marker = match[1]
        if (marker) {
            if (!fence) fence = marker
            else if (marker.startsWith(fence) && !match[2]?.trim()) fence = ''
        } else if (!fence && match[3]!.length <= level) {
            if (start !== undefined && end === undefined) end = match.index
            if (match[3]!.length === level && match[4]!.trim() === title) {
                if (start !== undefined)
                    throw new Error(`Duplicate Markdown heading: ${title}`)
                start = match.index + match[0].length
            }
        }
    }
    if (start === undefined)
        throw new Error(`Missing Markdown heading: ${title}`)
    return markdown.slice(start, end).trim()
}

export function releaseHighlights(changelog: string, tag: string): string {
    const bullets = section(
        section(changelog.replaceAll('\r\n', '\n'), 2, tag),
        3,
        'Highlights',
    )
    if (
        !/^[-*] \S/.test(bullets) ||
        bullets
            .split('\n')
            .some((line) => line && !/^(?:[-*] \S|[ \t]+\S)/.test(line))
    )
        throw new Error(`Expected Markdown highlight bullets for ${tag}`)
    return bullets
}

export function releaseBenchmarks(
    raw: unknown,
    readme: string,
    repository: string,
    tag: string,
    previous: string,
    publishedBaseline: unknown,
    previousCommit: string,
) {
    if (!Array.isArray(raw))
        throw new Error('Expected paired release benchmark data')
    const groups = raw.map((group: unknown) => {
        if (
            !isRecord(group) ||
            !isBenchmarkResults(group.baseline) ||
            !isBenchmarkResults(group.candidate) ||
            (group.comparison !== undefined &&
                !isBenchmarkResults(group.comparison))
        )
            throw new Error(
                'Expected a baseline and candidate benchmark result in every group',
            )
        return {
            baseline: group.baseline,
            candidate: group.candidate,
            ...(group.comparison ? { comparison: group.comparison } : {}),
        }
    })
    // A same-run archive measured both releases on each runner. Older
    // archives compare the candidate with the predecessor's published run.
    const sameRun = groups.every(
        ({ baseline, candidate }) =>
            baseline.environment.ci?.runUrl ===
            candidate.environment.ci?.runUrl,
    )
    const comparison = sameRun
        ? compareReleases(groups, 'paired')
        : comparePublishedReleases(
              publishedBaseline,
              groups.map(({ candidate }) => candidate),
          )
    if (
        `v${comparison.baseline.version}` !== previous ||
        `v${comparison.candidate.version}` !== tag
    )
        throw new Error('Measured versions must match the release range')
    if (sameRun && comparison.baseline.commit !== previousCommit)
        throw new Error(
            'The paired baseline must be the published predecessor tag',
        )
    if (!isDeepStrictEqual(raw, comparison.groups))
        throw new Error(
            sameRun
                ? 'The benchmark archive must match its paired measurements'
                : 'The benchmark archive must preserve the published baseline and contain only RentnerPDF measurements',
        )
    const runPrefix = `${repository}/actions/runs/`
    const runId = comparison.runUrl?.startsWith(runPrefix)
        ? comparison.runUrl.slice(runPrefix.length)
        : ''
    if (
        !/^[1-9]\d*$/.test(runId) ||
        !comparison.baselineRunUrl?.startsWith(runPrefix) ||
        comparison.groups.some(({ baseline, candidate }) =>
            [baseline, candidate].some(
                (result) =>
                    result.environment.ci?.provider !== 'github-actions',
            ),
        )
    )
        throw new Error(
            'Expected published and candidate measurements from official GitHub Actions runs',
        )

    // Use the report publisher's own table and formatter to verify every committed measurement and link.
    const expected = command(
        process.execPath,
        ['--no-env-file', 'fmt', '--no-script', '--stdin-filepath=README.md'],
        performanceSection(comparison, {
            repository,
            report: 'docs/benchmarks.md',
        }),
    )
    const normalized = readme.replaceAll('\r\n', '\n')
    if (
        replacePerformance(normalized, expected).trimEnd() !==
        normalized.trimEnd()
    )
        throw new Error(
            'The README Performance section differs from the committed benchmark results',
        )
    const text = section(normalized, 2, 'Performance').replaceAll(
        /\]\((docs\/benchmarks\.md|benchmarks\/references\/viewer\.json)(?=[#)])/g,
        `](${repository}/blob/${tag}/$1`,
    )
    return { text, measured: comparison.candidate.commit, runId }
}

interface Account {
    readonly login: string
    readonly id: number
    readonly type: 'User' | 'Bot'
}

/** Only GitHub's mapped author accounts count. Commit author names and emails are free text. */
export function contributors(
    pages: unknown,
    base: string,
    head: string,
): string {
    if (!Array.isArray(pages) || !pages.length)
        throw new Error('Missing GitHub comparison')
    const accounts = new Map<number, Account>()
    const commits = new Set<string>()
    let total: number | undefined
    for (const page of pages as unknown[]) {
        if (
            !isRecord(page) ||
            page.status !== 'ahead' ||
            page.base !== base ||
            page.mergeBase !== base ||
            !positiveInteger(page.total) ||
            (total !== undefined && total !== page.total) ||
            !Array.isArray(page.commits)
        )
            throw new Error(
                'GitHub comparison does not match the release range',
            )
        total = page.total
        for (const commit of page.commits as unknown[]) {
            if (
                !isRecord(commit) ||
                typeof commit.sha !== 'string' ||
                !sha.test(commit.sha) ||
                commits.has(commit.sha)
            )
                throw new Error('Invalid or duplicate GitHub comparison commit')
            commits.add(commit.sha)
            const account = commit.author
            if (account === null) continue
            if (
                !isRecord(account) ||
                !positiveInteger(account.id) ||
                typeof account.login !== 'string' ||
                !/^[a-z0-9][a-z0-9_-]*(?:\[bot\])?$/i.test(account.login) ||
                (account.type !== 'User' && account.type !== 'Bot')
            )
                throw new Error('Unexpected GitHub contributor identity')
            accounts.set(account.id, {
                id: account.id,
                login: account.login,
                type: account.type,
            })
        }
    }
    if (total !== commits.size || !commits.has(head))
        throw new Error('Incomplete GitHub comparison')
    const sorted = [...accounts.values()].toSorted((a, b) =>
        a.login.localeCompare(b.login, 'en'),
    )
    const people = sorted.filter(({ type }) => type === 'User')
    const bots = sorted.filter(({ type }) => type === 'Bot')
    const entries = people.map(
        ({ id, login }) =>
            `<a href="https://github.com/${login}"><img src="https://avatars.githubusercontent.com/u/${id}?s=80" alt="${login}" width="40"></a>`,
    )
    for (const { login } of bots) {
        const app = login.replace(/\[bot\]$/i, '')
        entries.push(
            app === 'dependabot'
                ? 'Dependency updates by [Dependabot](https://github.com/apps/dependabot).'
                : `Automation by [${app}](https://github.com/apps/${app}).`,
        )
    }
    return entries.length
        ? `## ${people.length === 1 ? 'Contributor' : 'Contributors'}\n\n${entries.join('\n\n')}`
        : ''
}

export function releaseNotes(
    repository: string,
    tag: string,
    previous: string,
    highlights: string,
    benchmark: string,
    credits: string,
): string {
    const tagged = `${repository}/blob/${tag}`
    return (
        [
            `![RentnerPDF release banner](${repository}/releases/download/${tag}/release-banner.png)`,
            '## ✨ Highlights',
            highlights,
            '## ⚡ Benchmarks',
            benchmark,
            '## 📦 Install or update',
            '**Install**',
            '```sh\nbun install @rentnerkev/pdf\n```',
            '**Update**',
            '```sh\nbun update @rentnerkev/pdf\n```',
            `[npm versions](https://www.npmjs.com/package/@rentnerkev/pdf?activeTab=versions) · [Quick start](${tagged}/README.md#quick-start) · [Full changelog](${repository}/compare/${previous}...${tag}) · [Verify release signatures](${tagged}/.github/AUTOMATION.md#verify-release-signatures)`,
            credits,
        ]
            .filter(Boolean)
            .join('\n\n') + '\n'
    )
}

function sourceVersion(commit: string, name: string): string {
    const value: unknown = JSON.parse(
        command('git', ['show', `${commit}:package.json`]),
    )
    if (
        !isPackageIdentity(value) ||
        value.name !== name ||
        !('private' in value) ||
        value.private !== true
    )
        throw new Error(
            'Expected the committed private RentnerPDF source manifest',
        )
    return value.version
}

function githubPages(endpoint: string, projection: string): unknown[] {
    // Produce one compact JSON value per page and discard unrelated API fields.
    return command('gh', [
        'api',
        '--paginate',
        endpoint,
        '--jq',
        `${projection} | @json`,
    ])
        .split('\n')
        .map((page) => JSON.parse(page) as unknown)
}

/**
 * The run measured `measured` with this repository's own code. A labeled
 * pull request run measures its head commit (`head_sha`); one from a fork
 * runs the fork's harness and workflow, so its results do not count.
 */
export function verifyMeasuredRun(
    run: unknown,
    repository: string,
    measured: string,
): void {
    if (
        !isRecord(run) ||
        run.path !== '.github/workflows/benchmark-report.yml' ||
        run.conclusion !== 'success' ||
        run.head_sha !== measured ||
        !isRecord(run.repository) ||
        run.repository.full_name !== repository ||
        !isRecord(run.head_repository) ||
        run.head_repository.full_name !== repository
    )
        throw new Error(
            'Expected a successful benchmark workflow for the measured candidate commit',
        )
}

function prepareNotes(directory: string): void {
    const { repository, packageName } = repositoryPolicy()
    const url = `https://github.com/${repository}`
    const head = requiredEnv('GITHUB_SHA')
    if (!sha.test(head) || command('git', ['rev-parse', 'HEAD']) !== head)
        throw new Error('Check out the exact release-note candidate')
    const version = sourceVersion(head, packageName)
    const tag = `v${version}`
    const releasePages = githubPages(
        `repos/${repository}/releases?per_page=100`,
        'map({id,tag_name,draft,prerelease,published_at})',
    )
    const previous = previousStableTag(version, releasePages)
    const base = command('git', [
        'rev-parse',
        '--verify',
        `refs/tags/${previous}^{commit}`,
    ])
    if (!sha.test(base) || `v${sourceVersion(base, packageName)}` !== previous)
        throw new Error(
            'Published baseline tag and its package version must agree',
        )
    command('git', [
        'merge-base',
        '--is-ancestor',
        base,
        'refs/remotes/origin/main',
    ])
    const read = (path: string) => command('git', ['show', `${head}:${path}`])
    const highlights = releaseHighlights(read('CHANGELOG.md'), tag)
    const benchmark = releaseBenchmarks(
        JSON.parse(read('docs/benchmark-results.json')),
        read('README.md'),
        url,
        tag,
        previous,
        JSON.parse(
            command('git', ['show', `${base}:docs/benchmark-results.json`]),
        ),
        base,
    )
    const run = api(
        `repos/${repository}/actions/runs/${benchmark.runId}`,
        isRecord,
    )
    verifyMeasuredRun(run, repository, benchmark.measured)

    // A squash merge can leave the measured revision reachable only through the release PR.
    try {
        command('git', ['cat-file', '-e', `${benchmark.measured}^{commit}`])
    } catch {
        command('git', [
            'fetch',
            '--no-tags',
            '--no-write-fetch-head',
            'origin',
            benchmark.measured,
        ])
    }
    command('git', ['merge-base', '--is-ancestor', base, benchmark.measured])
    if (sourceVersion(benchmark.measured, packageName) !== version)
        throw new Error('Measured commit has a different package version')
    const changedInputs = command('git', [
        'diff',
        '--name-only',
        benchmark.measured,
        head,
        '--',
        'core',
        'web/src',
        'scripts',
        'fixtures',
        'package.json',
        'bun.lock',
        'bunfig.toml',
        'tsconfig.json',
        'benchmarks/src',
        'benchmarks/viewer',
        'benchmarks/package.json',
        'benchmarks/bun.lock',
        ':(exclude)benchmarks/src/lib/publish*.ts',
        ':(exclude)benchmarks/src/lib/release-comparison.ts',
        ':(exclude)benchmarks/src/publish.ts',
        ':(exclude)benchmarks/src/tests/**',
    ])
    if (changedInputs)
        throw new Error(
            'Engine or benchmark inputs differ from the measured release candidate',
        )
    const pages = githubPages(
        `repos/${repository}/compare/${previous}...${head}?per_page=100`,
        '{status,base:.base_commit.sha,mergeBase:.merge_base_commit.sha,total:.total_commits,commits:[.commits[] | {sha,author:(.author | if . == null then null else {id,login,type} end)}]}',
    )
    const body = releaseNotes(
        url,
        tag,
        previous,
        highlights,
        benchmark.text,
        contributors(pages, base, head),
    )
    const image = execFileSync('git', ['show', `${head}:${banner}`])
    mkdirSync(directory, { recursive: true })
    writeFileSync(
        join(directory, 'release-title.txt'),
        `RentnerPDF ${version}\n`,
    )
    writeFileSync(join(directory, 'release-notes.md'), body)
    writeFileSync(join(directory, 'release-banner.png'), image)
}

if (isMain(import.meta.url)) {
    const [directory, ...rest] = Bun.argv.slice(2)
    if (!directory || rest.length)
        throw new Error('Expected the release-note output directory')
    prepareNotes(directory)
}
