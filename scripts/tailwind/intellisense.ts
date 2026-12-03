// Verifies Tailwind CSS IntelliSense with `@rentnerkev/pdf/tailwind.css`
// by driving the extension's language server over LSP in (a) a Bun-only
// service and (b) a temporary copy of the TanStack Start fixture:
//
//     bun run intellisense:check [bun|tanstack|all] [--tanstack-source <path>] [--keep]
//
// Needs network access for `bun install` in the temporary projects, which
// are deleted afterwards unless `--keep` is given. TANSTACK_DUMMY or
// `--tanstack-source` can select an alternate source directory.
import { mkdtemp, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import {
    createBunServiceProject,
    createPdfPackage,
    createTanstackProject,
    installLanguageServer,
    LANGUAGE_SERVER_VERSION,
} from './intellisense/projects.ts'
import { runScenario } from './intellisense/run.ts'
import type {
    ScenarioProject,
    ScenarioReport,
} from './intellisense/Types/intellisense.ts'

const args = process.argv.slice(2)
const which = args.find((arg) => !arg.startsWith('--')) ?? 'all'
const keep = args.includes('--keep')
const sourceIndex = args.indexOf('--tanstack-source')
const fixture = fileURLToPath(
    new URL('../../.github/fixtures/tanstack-start/', import.meta.url),
)
const tanstackSource =
    sourceIndex >= 0
        ? (args[sourceIndex + 1] ?? '')
        : (process.env.TANSTACK_DUMMY ?? fixture)

const tempRoot = await mkdtemp(join(tmpdir(), 'rentnerpdf-intellisense-'))
const reports: ScenarioReport[] = []

try {
    await createPdfPackage(tempRoot)
    const serverBin = await installLanguageServer(tempRoot)
    const scenario = async (create: () => Promise<ScenarioProject>) => {
        const started = performance.now()
        const project = await create()
        reports.push(
            await runScenario(
                project,
                Math.round(performance.now() - started),
                serverBin,
            ),
        )
    }
    if (which === 'bun' || which === 'all') {
        await scenario(() => createBunServiceProject(tempRoot))
    }
    if (which === 'tanstack' || which === 'all') {
        await scenario(() => createTanstackProject(tempRoot, tanstackSource))
    }
} finally {
    if (keep) console.log(`Kept ${tempRoot}`)
    else await rm(tempRoot, { recursive: true, force: true })
}

console.log(
    JSON.stringify(
        { languageServer: LANGUAGE_SERVER_VERSION, reports },
        null,
        4,
    ),
)
if (reports.some((report) => !report.ok)) process.exitCode = 1
