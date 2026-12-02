import {
    api,
    command,
    eventData,
    isMain,
    isRecord,
    output,
    requiredEnv,
} from '../lib/runtime.ts'
import type { BotCommit, PullRequest } from './Types/dependabot.types.ts'
import { verifiedDependabotCommits } from './dependabot-provenance.ts'
import { isBotCommits, isPullRequest } from './dependabotValidation.ts'

const oid = /^[a-f0-9]{40}$/
const cargoPath =
    /^core\/(?:Cargo\.lock|Cargo\.toml|crates\/[^/]+\/Cargo\.toml)$/

export function eligibleCargoPullRequest(
    event: PullRequest,
    current: PullRequest,
    repository: string,
): boolean {
    return (
        current.number === event.number &&
        current.user.login === 'dependabot[bot]' &&
        current.state === 'open' &&
        !current.draft &&
        current.base.ref === 'main' &&
        current.head.repo.full_name === repository &&
        current.head.ref === event.head.ref &&
        current.head.ref.startsWith('dependabot/cargo/') &&
        current.head.sha === event.head.sha &&
        oid.test(current.head.sha) &&
        oid.test(event.base.sha)
    )
}

export function cargoUpdatePaths(diff: string): boolean {
    const entries = diff.split('\0')
    if (
        entries.pop() !== '' ||
        entries.length === 0 ||
        entries.length % 2 !== 0
    )
        return false
    return entries.every((entry, index) =>
        index % 2 === 0 ? entry === 'M' : cargoPath.test(entry),
    )
}

function isComparison(value: unknown): value is { commits: BotCommit[] } {
    return (
        isRecord(value) &&
        isBotCommits(value.commits) &&
        value.total_commits === value.commits.length
    )
}

function verifyCargoUpdate(): void {
    if (requiredEnv('GITHUB_ACTOR') !== 'dependabot[bot]') return
    const repository = requiredEnv('GITHUB_REPOSITORY')
    const { pull_request: event } = eventData(
        (value): value is { pull_request: PullRequest } =>
            isRecord(value) && isPullRequest(value.pull_request),
    )
    const pullRequest = api(
        `repos/${repository}/pulls/${event.number}`,
        isPullRequest,
    )
    if (!eligibleCargoPullRequest(event, pullRequest, repository)) return

    const head = pullRequest.head.sha
    const base = command('git', ['merge-base', event.base.sha, head])
    const paths = command('git', [
        'diff',
        '--name-status',
        '--no-renames',
        '-z',
        base,
        head,
        '--',
    ])
    if (!cargoUpdatePaths(paths)) return

    const { commits } = api(
        `repos/${repository}/compare/${base}...${head}`,
        isComparison,
    )
    if (!verifiedDependabotCommits(commits)) return

    output('base', base)
    output('head', head)
}

if (isMain(import.meta.url)) verifyCargoUpdate()
