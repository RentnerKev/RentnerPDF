import { rmSync } from 'node:fs'
import { join } from 'node:path'
import { installBrowsers, runPlaywright } from './lib/playwright.ts'
import { freePort, withServer } from '../../../.github/scripts/lib/process.ts'
import type { BrowserSelection } from './lib/Types/playwright.types.ts'
import { installFixture, type StagedPackages } from './staged-fixture.ts'

// The runnable examples in `examples/` (#321): a consumer check installs one
// with the staged packages like a fixture, builds it, starts its production
// server and runs the Playwright tests of its framework's fixture against
// that server in the selected browsers.

/** A process that serves the built example. */
export interface ExampleServer {
    readonly program: string
    readonly args: readonly string[]
    /** Added to the check's environment. */
    readonly env?: NodeJS.ProcessEnv
}

/** How a consumer check builds and serves one example. */
export interface RunnableExample {
    /** The example's directory. */
    readonly directory: string
    /** What its build and its dev server write into the project. */
    readonly generated: readonly string[]
    /** Builds the installed copy and type-checks it. */
    build(project: string, env: NodeJS.ProcessEnv): Promise<void>
    /** The production server of the build, on 127.0.0.1 and `port`. */
    server(project: string, port: number): ExampleServer
}

/**
 * Installs and builds the example, then runs the Playwright tests of the
 * installed fixture in `tests` against its server. `EXAMPLE_URL` passes
 * the server's origin to the tests.
 */
export async function checkExample(
    example: RunnableExample,
    tests: string,
    staged: StagedPackages,
    env: NodeJS.ProcessEnv,
    selection: BrowserSelection,
): Promise<void> {
    const project = await installFixture(
        example.directory,
        staged,
        example.generated,
    )
    try {
        await example.build(project, env)
        const playwright = join(tests, 'node_modules/@playwright/test/cli.js')
        await installBrowsers(playwright, selection, tests, env)
        const port = await freePort()
        const server = example.server(project, port)
        await withServer(
            server.program,
            server.args,
            project,
            { ...env, ...server.env },
            port,
            (origin) =>
                runPlaywright({
                    playwright,
                    project: tests,
                    projects: selection.browsers,
                    env: { ...env, EXAMPLE_URL: origin },
                    artifacts: selection.artifacts,
                }),
        )
    } finally {
        rmSync(project, { recursive: true, force: true })
    }
}
