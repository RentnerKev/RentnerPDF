import { cpSync, existsSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { flagValues } from '../../../../scripts/lib/args.ts'
import { run } from '../../../../scripts/lib/process.ts'
import type {
    BrowserName,
    BrowserSelection,
    PlaywrightRun,
} from './Types/playwright.types.ts'

// The Playwright steps of the browser checks: the selected browsers, their
// download and the test run whose results are kept for failed tests.

/**
 * `--browser` (repeatable; Chromium and Firefox by default),
 * `--install-browsers`, `--with-deps` and `--artifacts <directory>`.
 */
export function parseBrowserSelection(
    args: readonly string[],
): BrowserSelection {
    const browsers = flagValues(args, '--browser')
    if (
        !browsers.every(
            (name): name is BrowserName =>
                name === 'chromium' || name === 'firefox',
        )
    )
        throw new Error('Unsupported --browser (chromium, firefox)')
    const artifacts = flagValues(args, '--artifacts')[0]
    return {
        browsers: browsers.length === 0 ? ['chromium', 'firefox'] : browsers,
        installBrowsers: args.includes('--install-browsers'),
        withDependencies: args.includes('--with-deps'),
        ...(artifacts === undefined ? {} : { artifacts: resolve(artifacts) }),
    }
}

/** Playwright's CLI in the `node_modules` of a project. */
export function playwrightBin(project: string): string {
    return join(project, 'node_modules/@playwright/test/cli.js')
}

/** Downloads the selected browsers when the selection asks for it. */
export async function installBrowsers(
    playwright: string,
    selection: BrowserSelection,
    project: string,
    env: NodeJS.ProcessEnv,
): Promise<void> {
    if (selection.installBrowsers)
        await run(
            'node',
            [
                playwright,
                'install',
                ...(selection.withDependencies ? ['--with-deps'] : []),
                ...selection.browsers,
            ],
            project,
            env,
        )
}

/** Runs the Playwright tests and copies their results, even when they fail. */
export async function runPlaywright({
    playwright,
    project,
    projects,
    file,
    workers,
    env,
    artifacts,
}: PlaywrightRun): Promise<void> {
    try {
        await run(
            'node',
            [
                playwright,
                'test',
                ...(file === undefined ? [] : [file]),
                ...projects.map((name) => `--project=${name}`),
                ...(workers === undefined ? [] : [`--workers=${workers}`]),
            ],
            project,
            env,
        )
    } finally {
        const results = join(project, 'test-results')
        if (artifacts !== undefined && existsSync(results))
            cpSync(results, artifacts, { recursive: true })
    }
}
