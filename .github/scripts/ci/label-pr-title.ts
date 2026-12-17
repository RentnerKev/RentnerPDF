import {
    api,
    command,
    eventData,
    isMain,
    isRecord,
    output,
    parseJson,
    positiveInteger,
} from '../lib/runtime.ts'
import { repositoryPolicy } from '../lib/repository.ts'
import { parsePrTitle } from './validate-pr-title.ts'
import type { CommitType } from './validate-pr-title.ts'

// Types without an entry get no label. `.github/labeler.yml` sets `ci` from
// the changed paths. `security` marks verified fixes and stays manual.
const typeLabels: Partial<Record<CommitType, string>> = {
    feat: 'enhancement',
    fix: 'bug',
    docs: 'documentation',
    perf: 'performance',
    refactor: 'refactoring',
    deps: 'dependencies',
}
const breakingLabel = 'breaking-change'
const managedLabels = new Set([...Object.values(typeLabels), breakingLabel])

/** The account behind the workflow token. */
const automationLogin = 'github-actions[bot]'

interface TitleRunEvent {
    readonly workflow_run: {
        readonly head_branch: string
        readonly head_repository: { readonly owner: { readonly login: string } }
    }
}

interface PullRequest {
    readonly number: number
    readonly title: string
    readonly labels: readonly { readonly name: string }[]
}

interface IssueEvent {
    readonly event: string
    readonly actor?: { readonly login: string } | null
    readonly label?: { readonly name: string }
}

function isTitleRunEvent(value: unknown): value is TitleRunEvent {
    if (!isRecord(value) || !isRecord(value.workflow_run)) return false
    const { head_branch: branch, head_repository: head } = value.workflow_run
    return (
        typeof branch === 'string' &&
        branch !== '' &&
        isRecord(head) &&
        isRecord(head.owner) &&
        typeof head.owner.login === 'string'
    )
}

function isPullRequests(value: unknown): value is PullRequest[] {
    return (
        Array.isArray(value) &&
        value.every(
            (pr: unknown) =>
                isRecord(pr) &&
                positiveInteger(pr.number) &&
                typeof pr.title === 'string' &&
                Array.isArray(pr.labels) &&
                pr.labels.every(
                    (label: unknown) =>
                        isRecord(label) && typeof label.name === 'string',
                ),
        )
    )
}

function isIssueEvents(value: unknown): value is IssueEvent[] {
    return (
        Array.isArray(value) &&
        value.every(
            (event: unknown) =>
                isRecord(event) &&
                typeof event.event === 'string' &&
                (event.actor === undefined ||
                    event.actor === null ||
                    (isRecord(event.actor) &&
                        typeof event.actor.login === 'string')) &&
                (event.label === undefined ||
                    (isRecord(event.label) &&
                        typeof event.label.name === 'string')),
        )
    )
}

function isEventPages(value: unknown): value is IssueEvent[][] {
    return Array.isArray(value) && value.every(isIssueEvents)
}

/**
 * The event lists no pull request for a fork branch, so the branch finds it.
 * The branch name is untrusted and stays inside one encoded query value.
 */
export function pullRequestQuery({ workflow_run: run }: TitleRunEvent): string {
    const head = `${run.head_repository.owner.login}:${run.head_branch}`
    return `pulls?state=open&base=main&head=${encodeURIComponent(head)}`
}

export function titleLabels(title: string): string[] {
    const parsed = parsePrTitle(title)
    if (parsed === undefined) return []
    const label = typeLabels[parsed.type]
    return [
        ...(label === undefined ? [] : [label]),
        ...(parsed.breaking ? [breakingLabel] : []),
    ]
}

/** `stale` may contain labels that a person added. */
export function labelChanges(pr: Pick<PullRequest, 'title' | 'labels'>): {
    add: string[]
    stale: string[]
} {
    const current = pr.labels.map((label) => label.name)
    const wanted = titleLabels(pr.title)
    return {
        add: wanted.filter((label) => !current.includes(label)),
        stale: current.filter(
            (label) => managedLabels.has(label) && !wanted.includes(label),
        ),
    }
}

/** Keeps the labels that this workflow added last, so manual labels stay. */
export function automationLabels(
    labels: readonly string[],
    events: readonly IssueEvent[],
): string[] {
    return labels.filter(
        (name) =>
            events.findLast(
                ({ event, label }) =>
                    event === 'labeled' && label?.name === name,
            )?.actor?.login === automationLogin,
    )
}

function issueEvents(issue: string): IssueEvent[] {
    const endpoint = `${issue}/events?per_page=100`
    return parseJson(
        command('gh', ['api', '--paginate', '--slurp', endpoint]),
        isEventPages,
    ).flat()
}

if (isMain(import.meta.url)) {
    const { repository } = repositoryPolicy()
    const query = pullRequestQuery(eventData(isTitleRunEvent))
    const [pr] = api(`repos/${repository}/${query}`, isPullRequests)
    if (pr === undefined) {
        console.log('no open pull request')
    } else {
        const issue = `repos/${repository}/issues/${pr.number}`
        const { add, stale } = labelChanges(pr)
        const remove =
            stale.length === 0
                ? []
                : automationLabels(stale, issueEvents(issue))
        if (add.length > 0) api(`${issue}/labels`, 'POST', { labels: add })
        for (const label of remove)
            command('gh', [
                'api',
                '--method',
                'DELETE',
                `${issue}/labels/${encodeURIComponent(label)}`,
            ])
        output('pr-number', String(pr.number))
        console.log(
            `#${pr.number} added: ${add.join(', ') || 'none'}; removed: ${remove.join(', ') || 'none'}`,
        )
    }
}
