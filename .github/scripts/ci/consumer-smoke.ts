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

// Installs the packages into fresh consumer projects and runs a smoke import
// with each runtime. PRs use a local registry and release smoke tests can use
// npm. Optionally runs inside a Docker image (for example Alpine/musl).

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
    publicRegistry?: boolean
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
        publicRegistry: args.includes('--public'),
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

export function installCommand(manager: Manager): string[] {
    switch (manager) {
        case 'npm':
            return ['npm', 'install', '--no-audit', '--no-fund']
        case 'pnpm':
            return ['corepack', `pnpm@${managerVersions.pnpm}`, 'install']
        case 'yarn':
            return ['corepack', `yarn@${managerVersions.yarn}`, 'install']
        case 'bun':
            return ['bun', 'install']
    }
}

/**
 * Package manager configuration that routes only the `@rentnerkev` scope to
 * the local registry. Everything else (for example the binaries pnpm and Yarn
 * download for themselves) still comes from the public registry, as in a real
 * project.
 */
export function registryConfig(
    manager: Manager,
    registry: string,
): { file: string; content: string } {
    switch (manager) {
        case 'npm':
        case 'pnpm':
            return {
                file: '.npmrc',
                content: `@rentnerkev:registry=${registry}/\n`,
            }
        case 'yarn':
            return {
                file: '.yarnrc.yml',
                content: [
                    'npmScopes:',
                    '  rentnerkev:',
                    `    npmRegistryServer: "${registry}"`,
                    'unsafeHttpWhitelist:',
                    '  - 127.0.0.1',
                    'nodeLinker: node-modules',
                    'enableTelemetry: false',
                    '',
                ].join('\n'),
            }
        case 'bun':
            return {
                file: 'bunfig.toml',
                content: `[install.scopes]\nrentnerkev = "${registry}/"\n`,
            }
    }
}

/** The consumer project's `smoke.mjs`, run with each runtime. */
export function smokeSource(wasm: boolean): string {
    if (!wasm)
        return [
            "import { createEngine } from '@rentnerkev/pdf'",
            "const engine = await createEngine({ backend: 'native' })",
            'const actual = engine.version',
            'await engine.close()',
            'if (actual !== process.argv[2]) throw new Error(`Engine.version ${actual}, expected ${process.argv[2]}`)',
            'console.log(`native Engine.version ${actual}`)',
            '',
        ].join('\n')
    return [
        "import { readFile } from 'node:fs/promises'",
        "import { createRequire } from 'node:module'",
        "import { createEngine } from '@rentnerkev/pdf'",
        "import { createWorkerEngine, serveRenderWorker } from '@rentnerkev/pdf/worker'",
        "import init, { engineVersion } from '@rentnerkev/pdf-wasm'",
        'const require = createRequire(import.meta.url)',
        "const wasm = await readFile(require.resolve('@rentnerkev/pdf-wasm/rentnerpdf_wasm_bg.wasm'))",
        'await init({ module_or_path: wasm })',
        'const actual = engineVersion()',
        'if (actual !== process.argv[2]) throw new Error(`engineVersion ${actual}, expected ${process.argv[2]}`)',
        '// The main package finds the WebAssembly package on its own.',
        "const engine = await createEngine({ backend: 'wasm' })",
        'if (engine.version !== actual) throw new Error(`Engine.version ${engine.version}, expected ${actual}`)',
        "const pdf = engine.renderSync({ pages: [{ children: [{ t: 'text', text: 'Hello' }] }] })",
        "if (new TextDecoder().decode(pdf.subarray(0, 5)) !== '%PDF-') throw new Error('no PDF from the WebAssembly engine')",
        '// The browser worker protocol of @rentnerkev/pdf/worker over a MessageChannel.',
        'const channel = new MessageChannel()',
        'serveRenderWorker(channel.port2)',
        'const worker = await createWorkerEngine({ worker: channel.port1 })',
        'if (worker.version !== actual) throw new Error(`WorkerEngine.version ${worker.version}, expected ${actual}`)',
        "const fromWorker = await worker.render({ pages: [{ children: [{ t: 'text', text: 'Hello' }] }] })",
        'await worker.close()',
        'channel.port2.close()',
        "if (Buffer.compare(fromWorker, pdf) !== 0) throw new Error('the worker engine rendered different bytes')",
        '// A closed engine refuses further renders.',
        'await engine.close()',
        "try { engine.renderSync({ pages: [] }); throw new Error('the closed engine rendered') } catch (error) { if (error.code !== 'ENGINE_CLOSED') throw error }",
        'console.log(`wasm Engine.version ${actual}, ${pdf.length} PDF bytes, worker engine identical`)',
        '',
    ].join('\n')
}

function writeProject(
    project: string,
    manager: Manager,
    registry: string,
    dependencies: readonly PackageIndexEntry[],
    wasm: boolean,
): void {
    const versions = Object.fromEntries(
        dependencies.map((entry) => [entry.name, entry.version]),
    )
    writeFileSync(
        join(project, 'package.json'),
        `${JSON.stringify({ name: 'rentnerpdf-consumer', private: true, type: 'module', dependencies: versions }, null, 4)}\n`,
    )
    writeFileSync(join(project, 'smoke.mjs'), smokeSource(wasm))
    const config = registryConfig(manager, registry)
    writeFileSync(join(project, config.file), config.content)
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
    // The WebAssembly smoke installs the main package next to the
    // WebAssembly package, as a consumer without a native binary would.
    const names = options.wasm
        ? ['@rentnerkev/pdf', '@rentnerkev/pdf-wasm']
        : ['@rentnerkev/pdf']
    const dependencies = names.map((name) => {
        const entry = entries.find((candidate) => candidate.name === name)
        if (!entry) throw new Error(`${name} is not staged`)
        return entry
    })
    const [dependency] = dependencies
    if (!dependency) throw new Error('No package to install')
    const registry = options.publicRegistry
        ? undefined
        : await startLocalRegistry(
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
                registry?.url ?? 'https://registry.npmjs.org',
                dependencies,
                options.wasm,
            )
            const install = installCommand(manager)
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
        await registry?.close()
        for (const project of projects)
            rmSync(project, { recursive: true, force: true })
    }
}

if (isMain(import.meta.url))
    await consumerSmoke(parseOptions(process.argv.slice(2)))
