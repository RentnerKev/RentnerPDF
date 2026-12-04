import { spawn } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { isMain, parseJson } from '../lib/runtime.ts'
import {
    hostTargetName,
    nativeTargetByName,
    validPackageIndex,
} from '../release/packages.ts'
import type { PackageIndexEntry } from '../release/Types/packages.types.ts'
import { startLocalRegistry } from './local-registry.ts'

// Installs the packages into fresh consumer projects and runs a smoke import
// with each runtime (Node.js, Bun, Deno from the installed node_modules).
// PRs use a local registry and release smoke tests can use npm. Optionally
// runs inside a Docker image (for example Alpine/musl).

export type Manager = 'npm' | 'pnpm' | 'yarn' | 'bun'
export type Runtime = 'node' | 'bun' | 'deno'

const runtimeNames: ReadonlySet<string> = new Set(['node', 'bun', 'deno'])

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
    if (!runtimes.every((r): r is Runtime => runtimeNames.has(r)))
        throw new Error('Unsupported --runtime')
    if (managers.length === 0 || runtimes.length === 0)
        throw new Error('At least one --manager and one --runtime are required')
    const wasm = args.includes('--wasm')
    const expectTarget = wasm
        ? 'wasm'
        : (values('--expect-target')[0] ?? hostTargetName())
    if (!wasm) nativeTargetByName(expectTarget)
    return {
        index: resolve(values('--index')[0] ?? 'packages/index.json'),
        managers,
        runtimes,
        expectTarget,
        dockerImage: values('--docker-image')[0],
        wasm,
        publicRegistry: args.includes('--public'),
    }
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

/**
 * The command that runs `smoke.mjs` with a runtime. Deno gets only the
 * permissions the package needs: reading its files and the environment,
 * and FFI for the native binding.
 */
export function runtimeCommand(runtime: Runtime, wasm: boolean): string[] {
    if (runtime !== 'deno') return [runtime, 'smoke.mjs']
    const ffi = wasm ? [] : ['--allow-ffi']
    return ['deno', 'run', '--allow-read', '--allow-env', ...ffi, 'smoke.mjs']
}

/**
 * Checks that the root entry resolves to `dist/index.js`: the `workerd`
 * condition is for Cloudflare Workers bundlers only.
 */
const rootEntryCheck = [
    "const entry = import.meta.resolve('@rentnerkev/pdf')",
    "if (!entry.endsWith('/dist/index.js')) throw new Error(`@rentnerkev/pdf resolves to ${entry}`)",
]

/**
 * The consumer project's `smoke.mjs`, run with each runtime. It imports
 * `process` and `Buffer`, which Deno does not provide as globals.
 */
export function smokeSource(wasm: boolean): string {
    if (!wasm)
        return [
            "import { existsSync } from 'node:fs'",
            "import { createRequire } from 'node:module'",
            "import { dirname, join } from 'node:path'",
            "import process from 'node:process'",
            "import { createEngine } from '@rentnerkev/pdf'",
            ...rootEntryCheck,
            'const require = createRequire(import.meta.url)',
            "const root = dirname(require.resolve('@rentnerkev/pdf/package.json'))",
            'const binary = join(root, `dist/native/rentnerpdf.${process.argv[3]}.node`)',
            'if (!existsSync(binary)) throw new Error(`Missing bundled native binary ${binary}`)',
            "const engine = await createEngine({ backend: 'native' })",
            'const actual = engine.version',
            "const pdf = engine.renderSync({ pages: [{ children: [{ t: 'text', text: 'Hello' }] }] })",
            "if (new TextDecoder().decode(pdf.subarray(0, 5)) !== '%PDF-') throw new Error('no PDF from the native engine')",
            'await engine.close()',
            'if (actual !== process.argv[2]) throw new Error(`Engine.version ${actual}, expected ${process.argv[2]}`)',
            'console.log(`native Engine.version ${actual}`)',
            '',
        ].join('\n')
    return [
        "import { Buffer } from 'node:buffer'",
        "import { readFile } from 'node:fs/promises'",
        "import { createRequire } from 'node:module'",
        "import process from 'node:process'",
        "import { createEngine, createWorkerEngine, serveRenderWorker } from '@rentnerkev/pdf'",
        ...rootEntryCheck,
        "import * as workerAlias from '@rentnerkev/pdf/worker'",
        "if (workerAlias.createWorkerEngine !== createWorkerEngine || workerAlias.serveRenderWorker !== serveRenderWorker) throw new Error('@rentnerkev/pdf/worker is not an alias of the root exports')",
        'const require = createRequire(import.meta.url)',
        "const wasm = await readFile(require.resolve('@rentnerkev/pdf/wasm-binary'))",
        "if (wasm.readUInt32BE(0) !== 0x0061736d) throw new Error('missing WebAssembly header')",
        "const engine = await createEngine({ backend: 'wasm' })",
        'const actual = engine.version',
        'if (actual !== process.argv[2]) throw new Error(`Engine.version ${actual}, expected ${process.argv[2]}`)',
        "const pdf = engine.renderSync({ pages: [{ children: [{ t: 'text', text: 'Hello' }] }] })",
        "if (new TextDecoder().decode(pdf.subarray(0, 5)) !== '%PDF-') throw new Error('no PDF from the WebAssembly engine')",
        '// The browser worker protocol over a MessageChannel.',
        'const channel = new MessageChannel()',
        'serveRenderWorker(channel.port2)',
        'const worker = await createWorkerEngine({ worker: channel.port1, wasmModule: new Uint8Array(wasm) })',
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
    dependency: PackageIndexEntry,
    wasm: boolean,
): void {
    const versions = { [dependency.name]: dependency.version }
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
    const [dependency] = entries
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
                dependency,
                options.wasm,
            )
            const install = installCommand(manager)
            const commands = options.runtimes.map((runtime) => [
                ...runtimeCommand(runtime, options.wasm),
                dependency.version,
                options.expectTarget,
            ])
            if (options.dockerImage) {
                const runtimes = commands
                    .map((command) => command.join(' '))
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
                for (const [program, ...args] of commands)
                    // oxlint-disable-next-line no-await-in-loop -- managers and runtimes run one after another against one registry
                    await run(program!, args, project)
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
