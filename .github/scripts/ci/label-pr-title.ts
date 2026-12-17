import {
    api,
    command,
    eventData,
    isMain,
    isRecord,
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

interface PullRequestEvent {
    readonly pull_request: {
        readonly number: number
        readonly title: string
        readonly labels: readonly { readonly name: string }[]
    }
    readonly changes?: { readonly title?: { readonly from: string } }
}

function isEvent(value: unknown): value is PullRequestEvent {
    if (!isRecord(value) || !isRecord(value.pull_request)) return false
    const { number, title, labels } = value.pull_request
    const changes = value.changes
    return (
        positiveInteger(number) &&
        typeof title === 'string' &&
        Array.isArray(labels) &&
        labels.every(
            (label) => isRecord(label) && typeof label.name === 'string',
        ) &&
        (changes === undefined ||
            (isRecord(changes) &&
                (changes.title === undefined ||
                    (isRecord(changes.title) &&
                        typeof changes.title.from === 'string'))))
    )
}

export function titleLabels(title: string): string[] {
    const parsed = parsePrTitle(title)
    if (parsed === undefined) return []
    const label = typeLabels[parsed.type]
    return [
        ...(label === undefined ? [] : [label]),
        ...(parsed.breaking ? ['breaking-change'] : []),
    ]
}

/** Only labels of the previous title are removed, so manual labels stay. */
export function labelChanges({ pull_request: pr, changes }: PullRequestEvent): {
    add: string[]
    remove: string[]
} {
    const current = new Set(pr.labels.map((label) => label.name))
    const wanted = titleLabels(pr.title)
    const previous = titleLabels(changes?.title?.from ?? '')
    return {
        add: wanted.filter((label) => !current.has(label)),
        remove: previous.filter(
            (label) => current.has(label) && !wanted.includes(label),
        ),
    }
}

if (isMain(import.meta.url)) {
    const { repository } = repositoryPolicy()
    const event = eventData(isEvent)
    const { add, remove } = labelChanges(event)
    const endpoint = `repos/${repository}/issues/${event.pull_request.number}/labels`
    if (add.length > 0) api(endpoint, 'POST', { labels: add })
    for (const label of remove)
        command('gh', [
            'api',
            '--method',
            'DELETE',
            `${endpoint}/${encodeURIComponent(label)}`,
        ])
    console.log(
        `added: ${add.join(', ') || 'none'}; removed: ${remove.join(', ') || 'none'}`,
    )
}
