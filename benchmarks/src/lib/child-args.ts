import { isLibraryId } from '../adapters/index.ts'
import type { LibraryId } from '../adapters/Types/adapter.types.ts'
import { isDocumentScenarioId } from '../scenarios/index.ts'
import type { DocumentScenarioId } from '../scenarios/Types/scenario.types.ts'

type ChildMode = 'warm' | 'once'

interface ChildArgs {
    readonly library: LibraryId
    readonly scenario: DocumentScenarioId
    readonly mode: ChildMode
    readonly quick: boolean
    /** Where a warm run writes its first PDF for the correctness gate. */
    readonly out?: string
}

/** The value after the first `--<name>`; `undefined` without a value. */
export function flag(
    args: readonly string[],
    name: string,
): string | undefined {
    const index = args.indexOf(`--${name}`)
    return index < 0 ? undefined : args[index + 1]
}

export function childArgv(args: ChildArgs): string[] {
    return [
        '--library',
        args.library,
        '--scenario',
        args.scenario,
        '--mode',
        args.mode,
        ...(args.quick ? ['--quick'] : []),
        ...(args.out ? ['--out', args.out] : []),
    ]
}

export function parseChildArgs(args: readonly string[]): ChildArgs {
    const library = flag(args, 'library') ?? ''
    const scenario = flag(args, 'scenario') ?? ''
    const mode = flag(args, 'mode')
    if (!isLibraryId(library)) throw new Error(`unknown library: ${library}`)
    if (!isDocumentScenarioId(scenario))
        throw new Error(`unknown document scenario: ${scenario}`)
    if (mode !== 'warm' && mode !== 'once')
        throw new Error(`unknown mode: ${mode}`)
    const out = flag(args, 'out')
    return {
        library,
        scenario,
        mode,
        quick: args.includes('--quick'),
        ...(out ? { out } : {}),
    }
}
