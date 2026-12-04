import type { WorkflowSummary } from './Types/workflow.types.ts'
import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { isRecord } from '../lib/runtime.ts'

/** GitHub-owned publishers; their updates keep the automatic path. */
const firstParty = new Set(['actions', 'github'])

/** Triggers that run with the base repository's token on others' events. */
const privilegedTriggers = new Set(['pull_request_target', 'workflow_run'])

const localWorkflow = /^\.\/(\.github\/workflows\/[\w.-]+\.ya?ml)$/
const remoteAction = /^([\w.-]+)\/([\w.-]+)(?:\/[^@]*)?@/
const secretOtherThanToken = /\$\{\{\s*secrets\.(?!GITHUB_TOKEN\b)/

function triggers(on: unknown): string[] {
    if (typeof on === 'string') return [on]
    if (Array.isArray(on))
        return on.filter((name): name is string => typeof name === 'string')
    return isRecord(on) ? Object.keys(on) : []
}

function grantsWrite(permissions: unknown): boolean {
    if (typeof permissions === 'string') return permissions === 'write-all'
    return isRecord(permissions) && Object.values(permissions).includes('write')
}

function references(job: Record<string, unknown>): string[] {
    const steps: unknown[] = Array.isArray(job.steps) ? job.steps : []
    return [
        job.uses,
        ...steps.map((step) => isRecord(step) && step.uses),
    ].filter((uses): uses is string => typeof uses === 'string')
}

/** Reads the privileges and the referenced actions of a workflow file. */
export function summarizeWorkflow(
    path: string,
    source: string,
): WorkflowSummary {
    const workflow: unknown = Bun.YAML.parse(source)
    if (!isRecord(workflow) || !isRecord(workflow.jobs))
        throw new Error(`${path} is not a workflow`)
    const jobs = Object.values(workflow.jobs).filter(isRecord)
    const uses = jobs.flatMap(references)
    const calls = uses.flatMap((reference) => {
        const called = localWorkflow.exec(reference)?.[1]
        return called === undefined ? [] : [called]
    })
    const actions = uses.flatMap((reference) => {
        const match = remoteAction.exec(reference)
        return match === null ? [] : [`${match[1]}/${match[2]}`.toLowerCase()]
    })
    const privileged =
        triggers(workflow.on).some((name) => privilegedTriggers.has(name)) ||
        grantsWrite(workflow.permissions) ||
        jobs.some(
            (job) =>
                grantsWrite(job.permissions) ||
                job.environment !== undefined ||
                job.secrets !== undefined,
        ) ||
        secretOtherThanToken.test(source)
    return {
        path,
        privileged,
        actions: [...new Set(actions)],
        calls: [...new Set(calls)],
    }
}

/** Summarizes every workflow in `directory` (`.github/workflows`). */
export function readWorkflows(directory: string): WorkflowSummary[] {
    return readdirSync(directory)
        .filter((name) => /\.ya?ml$/.test(name))
        .toSorted()
        .map((name) =>
            summarizeWorkflow(
                `.github/workflows/${name}`,
                readFileSync(join(directory, name), 'utf8'),
            ),
        )
}

/**
 * Third-party actions that run in a privileged workflow or in a reusable
 * workflow it calls, which runs with the caller's privileges and produces
 * its artifacts.
 */
export function privilegedActions(
    workflows: readonly WorkflowSummary[],
): Set<string> {
    const byPath = new Map(
        workflows.map((workflow) => [workflow.path, workflow]),
    )
    const pending = workflows.filter((workflow) => workflow.privileged)
    const reached = new Set(pending.map((workflow) => workflow.path))
    for (let next = pending.pop(); next !== undefined; next = pending.pop()) {
        for (const call of next.calls) {
            const called = byPath.get(call)
            if (called === undefined || reached.has(call)) continue
            reached.add(call)
            pending.push(called)
        }
    }
    const held = new Set<string>()
    for (const path of reached) {
        for (const action of byPath.get(path)?.actions ?? []) {
            const owner = action.split('/', 1)[0] ?? ''
            if (!firstParty.has(owner)) held.add(action)
        }
    }
    return held
}

/**
 * Whether an update needs a maintainer review: one of Dependabot's
 * comma-separated `dependency-names` is a held action. Missing names cannot
 * be checked, so they are held too.
 */
export function heldForReview(
    dependencyNames: string | undefined,
    held: ReadonlySet<string>,
): boolean {
    const names = (dependencyNames ?? '')
        .split(',')
        .map((name) => name.trim().toLowerCase())
        .filter((name) => name !== '')
    return names.length === 0 || names.some((name) => held.has(name))
}
