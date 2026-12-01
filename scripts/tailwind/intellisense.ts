// Verifies Tailwind CSS IntelliSense with `@rentnerkev/pdf/tailwind.css`
// by driving the extension's language server over LSP in (a) a Bun-only
// service and (b) a temporary copy of the TanstackDummy reference app:
//
//     bun run intellisense:check [bun|tanstack|all] [--tanstack-source <path>] [--keep]
//
// Needs network access for `bun install` in the temporary projects, which
// are deleted afterwards unless `--keep` is given. The TanstackDummy
// repository is only read through a shallow clone of its committed files.
import { mkdtemp, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
    createBunServiceProject,
    createPdfPackage,
    createTanstackDummyProject,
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
const tanstackSource =
    sourceIndex >= 0
        ? (args[sourceIndex + 1] ?? '')
        : (process.env.TANSTACK_DUMMY ?? 'C:/Repository/TanstackDummy')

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
        await scenario(() =>
            createTanstackDummyProject(tempRoot, tanstackSource),
        )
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
