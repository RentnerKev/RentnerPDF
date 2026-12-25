import { spawnSync } from 'node:child_process'
import {
    arch,
    availableParallelism,
    cpus,
    platform,
    release,
    totalmem,
} from 'node:os'
import type {
    CiRun,
    Environment,
    Runtime,
} from '../measure/Types/result.types.ts'

const output = (command: string, args: readonly string[]): string | null => {
    const result = spawnSync(command, args, { encoding: 'utf8' })
    return result.status === 0 ? result.stdout.trim() : null
}

/** Version of each runtime that is on the PATH; absent runtimes are skipped. */
export const runtimeVersions = (): Partial<Record<Runtime, string>> => {
    const bun = output('bun', ['--version'])
    const node = output('node', ['--version'])
    return {
        ...(bun ? { bun } : {}),
        ...(node ? { node: node.replace(/^v/, '') } : {}),
    }
}

/** The GitHub Actions run, when the harness runs in one. */
const ciRun = (
    env: Record<string, string | undefined> = process.env,
): CiRun | undefined => {
    const server = env.GITHUB_SERVER_URL
    const repository = env.GITHUB_REPOSITORY
    const runId = env.GITHUB_RUN_ID
    if (env.GITHUB_ACTIONS !== 'true' || !server || !repository || !runId) {
        return undefined
    }
    const image =
        env.ImageOS && env.ImageVersion
            ? `${env.ImageOS} ${env.ImageVersion}`
            : undefined
    const runner = env.RUNNER_ENVIRONMENT
    return {
        provider: 'github-actions',
        runUrl: `${server}/${repository}/actions/runs/${runId}`,
        ...(image ? { image } : {}),
        ...(runner === 'github-hosted' || runner === 'self-hosted'
            ? { runner }
            : {}),
        ...(env.GITHUB_RUN_ATTEMPT ? { attempt: env.GITHUB_RUN_ATTEMPT } : {}),
        ...(env.GITHUB_JOB ? { job: env.GITHUB_JOB } : {}),
    }
}

export const environment = (
    runtimes: Partial<Record<Runtime, string>>,
    quick: boolean,
): Environment => {
    const ci = ciRun()
    return {
        date: new Date().toISOString(),
        commit: output('git', ['rev-parse', 'HEAD']),
        os: `${platform()} ${release()}`,
        arch: arch(),
        cpu: cpus()[0]?.model.trim() ?? 'unknown',
        cores: cpus().length,
        availableCores: availableParallelism(),
        memoryBytes: totalmem(),
        runtimes,
        quick,
        ...(ci ? { ci } : {}),
    }
}
