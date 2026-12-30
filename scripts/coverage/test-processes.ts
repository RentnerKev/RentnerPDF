import { execFile, execFileSync } from 'node:child_process'
import { availableParallelism } from 'node:os'

/** Tests of one program that run together in a process. */
export interface TestGroup {
    readonly program: string
    readonly tests: readonly string[]
}

interface ProcessOptions {
    readonly cwd: string
    readonly env: Readonly<Record<string, string>>
}

/** Starting a process and writing its counters takes longer than most tests. */
const smallestGroup = 10
const groupsPerProcess = 4

/**
 * Splits the tests of a program so that several processes share them. Tests
 * next to each other often take equally long, so they go to different groups.
 */
export function testGroups(
    program: string,
    tests: readonly string[],
    processes: number,
): TestGroup[] {
    const count = Math.min(
        Math.ceil(tests.length / smallestGroup),
        processes * groupsPerProcess,
    )
    return Array.from({ length: count }, (_, group) => ({
        program,
        tests: tests.filter((_test, index) => index % count === group),
    }))
}

/** The tests that ran and those that are ignored, from the output of a program. */
export function testCount(output: string): number {
    const [, passed, ignored] =
        /^test result: ok\. (\d+) passed; 0 failed; (\d+) ignored;/m.exec(
            output,
        ) ?? []
    return Number(passed) + Number(ignored)
}

function listTests(program: string, options: ProcessOptions): string[] {
    const list = execFileSync(program, ['--list', '--format', 'terse'], {
        ...options,
        encoding: 'utf8',
    })
    return Array.from(list.matchAll(/^(.+): test$/gm), ([, name = '']) => name)
}

/** Runs a group and returns the output if a test failed or did not run. */
async function runGroup(
    { program, tests }: TestGroup,
    options: ProcessOptions,
): Promise<string | undefined> {
    return new Promise((finish) => {
        execFile(
            program,
            ['--test-threads=1', '--exact', ...tests],
            { ...options, encoding: 'utf8', maxBuffer: Infinity },
            (error, stdout, stderr) => {
                const complete =
                    error === null && testCount(stdout) === tests.length
                finish(
                    complete
                        ? undefined
                        : [program, stdout, stderr, error?.message].join('\n'),
                )
            },
        )
    })
}

/**
 * Runs all tests of the programs. The threads of a process share its coverage
 * counters and wait for each other, so every process has a single one.
 */
export async function runTestProcesses(
    programs: readonly string[],
    options: ProcessOptions,
): Promise<void> {
    const processes = availableParallelism()
    const groups = programs.flatMap((program) =>
        testGroups(program, listTests(program, options), processes),
    )
    const count = groups.reduce((sum, { tests }) => sum + tests.length, 0)
    console.log(
        `Running ${count} tests of ${programs.length} programs in ${processes} processes at a time`,
    )
    const waiting = groups.values()
    const failures: string[] = []
    await Promise.all(
        Array.from({ length: processes }, async () => {
            // The workers take the groups from the same iterator.
            for (const group of waiting) {
                // eslint-disable-next-line no-await-in-loop -- one group after another in each process
                const failure = await runGroup(group, options)
                if (failure !== undefined) failures.push(failure)
            }
        }),
    )
    if (failures.length > 0) {
        throw new Error(`Rust tests failed:\n\n${failures.join('\n\n')}`)
    }
}
