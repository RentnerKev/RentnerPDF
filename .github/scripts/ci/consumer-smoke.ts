import { spawn } from 'node:child_process'
import {
    existsSync,
    mkdtempSync,
    readFileSync,
    readdirSync,
    rmSync,
    writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { isMain, parseJson } from '../lib/runtime.ts'
import { hostTargetName, validPackageIndex } from '../release/packages.ts'
import type { PackageIndexEntry } from '../release/Types/packages.types.ts'
import { startLocalRegistry } from './local-registry.ts'

// Installs the staged packages from a local registry into fresh consumer
// projects with each package manager and runs a smoke import with each
// runtime. Optionally runs inside a Docker image (for example Alpine/musl).

export type Manager = 'npm' | 'pnpm' | 'yarn' | 'bun'
export type Runtime = 'node' | 'bun'

const managerVersions = { pnpm: '12.23.0', yarn: '4.19.0' } as const

export interface SmokeOptions {
    index: string
    managers: Manager[]
    runtimes: Runtime[]
    expectTarget: string
    dockerImage?: string
    wasm: boolean
}

function parseOptions(args: readonly string[]): SmokeOptions {
    const values = (flag: string): string[] =>
        args.flatMap((arg, index) =>
            arg === flag ? [args[index + 1] ?? ''] : [],
        )
    const managers = values('--manager')
    const runtimes = values('--runtime')
    if (
        !managers.every((m): m is Manager =>
            ['npm', 'pnpm', 'yarn', 'bun'].includes(m),
        )
    )
        throw new Error('Unsupported --manager')
    if (!runtimes.every((r): r is Runtime => ['node', 'bun'].includes(r)))
        throw new Error('Unsupported --runtime')
    if (managers.length === 0 || runtimes.length === 0)
        throw new Error('At least one --manager and one --runtime are required')
    return {
        index: resolve(values('--index')[0] ?? 'packages/index.json'),
        managers,
        runtimes,
        expectTarget: values('--expect-target')[0] ?? hostTargetName(),
        dockerImage: values('--docker-image')[0],
        wasm: args.includes('--wasm'),
    }
}

/** Platform package names installed in a consumer project (npm, Yarn, Bun and pnpm layouts). */
export function installedPlatformPackages(project: string): string[] {
    const found = new Set<string>()
    const scoped = join(project, 'node_modules', '@rentnerkev')
    if (existsSync(scoped))
        for (const name of readdirSync(scoped))
            if (/^pdf-(?!wasm$)/.test(name)) found.add(`@rentnerkev/${name}`)
    const pnpmStore = join(project, 'node_modules', '.pnpm')
    if (existsSync(pnpmStore))
        for (const name of readdirSync(pnpmStore)) {
            const match = /^@rentnerkev\+(pdf-[a-z0-9-]+)@/.exec(name)
            if (match && match[1] !== 'pdf-wasm')
                found.add(`@rentnerkev/${match[1]}`)
        }
    return [...found].toSorted()
}

export function installCommand(manager: Manager, registry: string): string[] {
    switch (manager) {
        case 'npm':
            return [
                'npm',
                'install',
                '--no-audit',
                '--no-fund',
                '--registry',
                registry,
            ]
        case 'pnpm':
            return [
                'corepack',
                `pnpm@${managerVersions.pnpm}`,
                'install',
                '--registry',
                registry,
            ]
        case 'yarn':
            return ['corepack', `yarn@${managerVersions.yarn}`, 'install']
        case 'bun':
            return ['bun', 'install']
    }
}

function smokeSource(wasm: boolean): string {
    if (!wasm)
        return [
            "import { engineVersion } from '@rentnerkev/pdf'",
            'const actual = engineVersion()',
            'if (actual !== process.argv[2]) throw new Error(`engineVersion ${actual}, expected ${process.argv[2]}`)',
            'console.log(`native engineVersion ${actual}`)',
            '',
        ].join('\n')
    return [
        "import { readFile } from 'node:fs/promises'",
        "import { createRequire } from 'node:module'",
        "import init, { engineVersion } from '@rentnerkev/pdf-wasm'",
        'const require = createRequire(import.meta.url)',
        "const wasm = await readFile(require.resolve('@rentnerkev/pdf-wasm/rentnerpdf_wasm_bg.wasm'))",
        'await init({ module_or_path: wasm })',
        'const actual = engineVersion()',
        'if (actual !== process.argv[2]) throw new Error(`engineVersion ${actual}, expected ${process.argv[2]}`)',
        'console.log(`wasm engineVersion ${actual}`)',
        '',
    ].join('\n')
}

function writeProject(
    project: string,
    manager: Manager,
    registry: string,
    dependency: PackageIndexEntry,
    wasm: boolean,
): void {
    writeFileSync(
        join(project, 'package.json'),
        `${JSON.stringify({ name: 'rentnerpdf-consumer', private: true, type: 'module', dependencies: { [dependency.name]: dependency.version } }, null, 4)}\n`,
    )
    writeFileSync(join(project, 'smoke.mjs'), smokeSource(wasm))
    if (manager === 'npm' || manager === 'pnpm')
        writeFileSync(join(project, '.npmrc'), `registry=${registry}/\n`)
    if (manager === 'yarn')
        writeFileSync(
            join(project, '.yarnrc.yml'),
            [
                `npmRegistryServer: "${registry}"`,
                'unsafeHttpWhitelist:',
                '  - 127.0.0.1',
                'nodeLinker: node-modules',
                'enableTelemetry: false',
                '',
            ].join('\n'),
        )
    if (manager === 'bun')
        writeFileSync(
            join(project, 'bunfig.toml'),
            `[install]\nregistry = "${registry}/"\n`,
        )
}

const environment = {
    ...process.env,
    COREPACK_ENABLE_DOWNLOAD_PROMPT: '0',
    COREPACK_ENABLE_STRICT: '0',
    YARN_ENABLE_IMMUTABLE_INSTALLS: 'false',
}

// Asynchronous on purpose: the local registry runs in this process and must
// keep serving requests while the package manager is installing.
function run(
    program: string,
    args: readonly string[],
    cwd: string,
): Promise<void> {
    return new Promise((resolveRun, rejectRun) => {
        const child = spawn(program, [...args], {
            cwd,
            env: environment,
            stdio: 'inherit',
            // Package manager shims on Windows are .cmd files; arguments are fixed.
            shell: process.platform === 'win32',
        })
        child.once('error', rejectRun)
        child.once('exit', (code) =>
            code === 0
                ? resolveRun()
                : rejectRun(
                      new Error(
                          `${program} ${args.join(' ')} failed in ${cwd}`,
                      ),
                  ),
        )
    })
}

function runInDocker(
    image: string,
    project: string,
    script: string,
): Promise<void> {
    const uid = process.getuid?.() ?? 1000
    const gid = process.getgid?.() ?? 1000
    return run(
        'docker',
        [
            'run',
            '--rm',
            '--network',
            'host',
            '--user',
            `${uid}:${gid}`,
            '-e',
            'HOME=/tmp',
            '-e',
            'COREPACK_ENABLE_DOWNLOAD_PROMPT=0',
            '-e',
            'COREPACK_ENABLE_STRICT=0',
            '-e',
            'YARN_ENABLE_IMMUTABLE_INSTALLS=false',
            '-v',
            `${project}:/consumer`,
            '-w',
            '/consumer',
            image,
            'sh',
            '-ec',
            script,
        ],
        project,
    )
}

export async function consumerSmoke(options: SmokeOptions): Promise<void> {
    const entries = parseJson(
        readFileSync(options.index, 'utf8'),
        validPackageIndex,
    )
    const dependencyName = options.wasm
        ? '@rentnerkev/pdf-wasm'
        : '@rentnerkev/pdf'
    const dependency = entries.find((entry) => entry.name === dependencyName)
    if (!dependency) throw new Error(`${dependencyName} is not staged`)
    const registry = await startLocalRegistry(
        entries,
        join(dirname(options.index), 'tarballs'),
    )
    const projects: string[] = []
    try {
        for (const manager of options.managers) {
            const project = mkdtempSync(
                join(tmpdir(), `rentnerpdf-${manager}-`),
            )
            projects.push(project)
            writeProject(
                project,
                manager,
                registry.url,
                dependency,
                options.wasm,
            )
            const install = installCommand(manager, registry.url)
            if (options.dockerImage) {
                const runtimes = options.runtimes
                    .map(
                        (runtime) =>
                            `${runtime} smoke.mjs ${dependency.version}`,
                    )
                    .join(' && ')
                // oxlint-disable-next-line no-await-in-loop -- managers and runtimes run one after another against one registry
                await runInDocker(
                    options.dockerImage,
                    project,
                    `${install.join(' ')} && ${runtimes}`,
                )
            } else {
                // oxlint-disable-next-line no-await-in-loop -- managers and runtimes run one after another against one registry
                await run(install[0]!, install.slice(1), project)
                for (const runtime of options.runtimes)
                    // oxlint-disable-next-line no-await-in-loop -- managers and runtimes run one after another against one registry
                    await run(
                        runtime,
                        ['smoke.mjs', dependency.version],
                        project,
                    )
            }
            if (!options.wasm) {
                const installed = installedPlatformPackages(project)
                const expected = [`@rentnerkev/pdf-${options.expectTarget}`]
                if (JSON.stringify(installed) !== JSON.stringify(expected))
                    throw new Error(
                        `${manager} installed ${installed.join(', ') || 'no platform package'}, expected ${expected[0]}`,
                    )
            }
            console.log(
                `ok: ${manager} (${options.runtimes.join(', ')}) ${options.wasm ? 'wasm' : options.expectTarget}`,
            )
        }
    } finally {
        await registry.close()
        for (const project of projects)
            rmSync(project, { recursive: true, force: true })
    }
}

if (isMain(import.meta.url))
    await consumerSmoke(parseOptions(process.argv.slice(2)))
