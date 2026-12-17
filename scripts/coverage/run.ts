import { spawnSync } from 'node:child_process'

/** Runs a command with inherited output and throws when it fails. */
export function run(
    program: string,
    args: readonly string[],
    options: {
        readonly cwd: string
        readonly env?: Readonly<Record<string, string>>
    },
): void {
    const { error, signal, status } = spawnSync(program, args, {
        cwd: options.cwd,
        env: { ...process.env, ...options.env },
        stdio: 'inherit',
    })
    if (error !== undefined) throw error
    if (status !== 0) {
        throw new Error(
            `${program} ${args.join(' ')} failed (${signal ?? status})`,
        )
    }
}
