import { writeFileSync } from 'node:fs'
import { eventData, isMain, isRecord } from '../lib/runtime.ts'

// The explicit acceptance path of the performance budgets (D-13 in
// docs/planning/06-performance.md): a maintainer labels the pull request,
// and its body names each accepted budget with a justification:
//
//     Performance-Regression-Accepted: s12-peak-rss: the shaping cache trades 20 MiB for 30 % speed
//
// This script reads both from the event payload (data, never interpolated
// into a shell) and writes the acceptance file that `bun run bench:budgets
// --acceptance <file>` reads. Other events accept nothing.

export const acceptanceLabel = 'performance-regression-accepted'
export const acceptanceLine = 'Performance-Regression-Accepted'

/** Justifications shorter than this are rejected as placeholders. */
const minimumJustification = 12

export interface Acceptance {
    readonly label: boolean
    readonly justifications: Readonly<Record<string, string>>
}

interface PullRequestEvent {
    readonly pull_request?: {
        readonly body?: string | null
        readonly labels?: readonly { readonly name?: string }[]
    }
}

function isEvent(value: unknown): value is PullRequestEvent {
    if (!isRecord(value)) return false
    const pr = value.pull_request
    if (pr === undefined) return true
    return (
        isRecord(pr) &&
        (pr.body === undefined ||
            pr.body === null ||
            typeof pr.body === 'string') &&
        (pr.labels === undefined || Array.isArray(pr.labels))
    )
}

const linePattern = new RegExp(
    `^\\s*${acceptanceLine}:\\s*([a-z0-9-]+)\\s*:\\s*(.+?)\\s*$`,
)

/** Budget ids with their justification, one `Performance-Regression-Accepted:` line each. */
export function justifications(body: string): Record<string, string> {
    const accepted: Record<string, string> = {}
    for (const line of body.split(/\r?\n/)) {
        const match = linePattern.exec(line)
        const id = match?.[1]
        const reason = match?.[2]
        if (id === undefined || reason === undefined) continue
        if (reason.length < minimumJustification || /^<.*>$/.test(reason)) {
            continue
        }
        accepted[id] = reason
    }
    return accepted
}

export function acceptance(event: PullRequestEvent): Acceptance {
    const pr = event.pull_request
    if (pr === undefined) return { label: false, justifications: {} }
    return {
        label: (pr.labels ?? []).some(
            (label) => label.name === acceptanceLabel,
        ),
        justifications: justifications(pr.body ?? ''),
    }
}

if (isMain(import.meta.url)) {
    const out = process.argv[2]
    if (out === undefined) {
        throw new Error('Usage: performance-acceptance.ts <out.json>')
    }
    const result = acceptance(eventData(isEvent))
    writeFileSync(out, `${JSON.stringify(result, null, 2)}\n`)
    const ids = Object.keys(result.justifications)
    process.stdout.write(
        `label ${result.label ? 'present' : 'absent'}; justified budgets: ${ids.length === 0 ? 'none' : ids.join(', ')}\n`,
    )
}
