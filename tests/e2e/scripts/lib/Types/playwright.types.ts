export type BrowserName = 'chromium' | 'firefox'

/** The browsers a check runs its Playwright tests in, and their setup. */
export interface BrowserSelection {
    browsers: BrowserName[]
    /** Download the browsers of the fixture's Playwright version first. */
    installBrowsers: boolean
    /** With the browsers, install their system packages (Linux CI). */
    withDependencies: boolean
    /** Where to copy Playwright's test results (traces of failed tests). */
    artifacts?: string
}

/** One run of a project's Playwright tests. */
export interface PlaywrightRun {
    /** Playwright's CLI in the project's node_modules. */
    readonly playwright: string
    readonly project: string
    /** The Playwright projects to run, each as `--project=<name>`. */
    readonly projects: readonly string[]
    /** The test file to run, such as `example.spec.ts`; all by default. */
    readonly file?: string | undefined
    /** How many tests run at a time; Playwright decides by default. */
    readonly workers?: number | undefined
    readonly env: NodeJS.ProcessEnv
    /** Where to copy the test results, also when the tests fail. */
    readonly artifacts?: string | undefined
}
