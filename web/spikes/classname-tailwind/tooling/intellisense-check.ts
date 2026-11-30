/**
 * Verifies Tailwind CSS IntelliSense with the prototype tailwind.css in
 * (a) a Bun-only service and (b) a temporary copy of TanstackDummy.
 *
 *     bun run intellisense [bun|tanstack|all] [--tanstack-source <path>] [--keep]
 *
 * Needs network access for `bun install` in the temporary projects. The
 * temporary directory is deleted afterwards unless `--keep` is given.
 */
import { mkdtemp, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

import {
    createBunServiceProject,
    createTanstackDummyProject,
} from './intellisense/projects.ts'
import { runScenario } from './intellisense/run.ts'
import type {
    ScenarioProject,
    ScenarioReport,
} from './intellisense/Types/intellisense.types.ts'

const args = process.argv.slice(2)
const which = args.find((arg) => !arg.startsWith('--')) ?? 'all'
const keep = args.includes('--keep')
const sourceIndex = args.indexOf('--tanstack-source')
const tanstackSource =
    sourceIndex >= 0
        ? (args[sourceIndex + 1] ?? '')
        : 'C:/Repository/TanstackDummy'

const tempRoot = await mkdtemp(join(tmpdir(), 'rentnerpdf-spike-f-'))
const reports: ScenarioReport[] = []

async function scenario(create: () => Promise<ScenarioProject>): Promise<void> {
    const started = performance.now()
    const project = await create()
    reports.push(
        await runScenario(project, Math.round(performance.now() - started)),
    )
}

try {
    if (which === 'bun' || which === 'all') {
        await scenario(() => createBunServiceProject(tempRoot))
    }
    if (which === 'tanstack' || which === 'all') {
        await scenario(() =>
            createTanstackDummyProject(tempRoot, tanstackSource),
        )
    }
} finally {
    if (keep) {
        console.log(`Kept ${tempRoot}`)
    } else {
        await rm(tempRoot, { recursive: true, force: true })
    }
}

console.log(JSON.stringify(reports, null, 2))
if (reports.some((report) => !report.ok)) {
    process.exitCode = 1
}
