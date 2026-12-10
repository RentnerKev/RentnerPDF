export interface ProbeExpectation {
    /** Marker in the probe template where completion is requested. */
    readonly marker: string
    /** Labels that must be among the suggestions. */
    readonly labels: readonly string[]
}

export interface ScenarioProject {
    readonly name: string
    readonly root: string
    /** Probe file path relative to `root`. */
    readonly probePath: string
    readonly probeTemplate: string
    readonly completions: readonly ProbeExpectation[]
    /** Class names whose hover must contain the given CSS text. */
    readonly hovers: readonly {
        readonly className: string
        readonly contains: string
    }[]
}

export interface CompletionReport {
    readonly marker: string
    readonly total: number
    readonly missing: readonly string[]
}

export interface ScenarioReport {
    readonly name: string
    readonly setupMs: number
    readonly firstCompletionMs: number
    readonly completions: readonly CompletionReport[]
    readonly hovers: readonly {
        readonly className: string
        readonly ok: boolean
        readonly text: string
    }[]
    readonly diagnostics: readonly string[]
    readonly ok: boolean
}

export type IntellisenseMode = 'bun' | 'tanstack' | 'all'

export interface IntellisenseOptions {
    readonly mode: IntellisenseMode
    /** Keeps the temporary projects for inspection. */
    readonly keep: boolean
    /** Source directory of the TanStack Start project to copy. */
    readonly tanstackSource: string
}
