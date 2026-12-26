import { spawn } from 'node:child_process'
import {
    copyFileSync,
    mkdirSync,
    mkdtempSync,
    readFileSync,
    rmSync,
    writeFileSync,
} from 'node:fs'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { linuxUsesMusl } from '../../../web/src/native/linux-libc.ts'
import { flagValues } from '../../../scripts/lib/args.ts'
import { isMain, isRecord, parseJson } from '../../../scripts/lib/runtime.ts'
import {
    hostTargetName,
    nativeTargetByName,
    npmPackageName,
    validPackageIndex,
} from '../../../scripts/package-targets.ts'
import type { PackageIndexEntry } from '../../../scripts/Types/package-targets.types.ts'
import { startLocalRegistry } from './local-registry.ts'

// Installs the packages into fresh consumer projects and runs a smoke import
// with each runtime (Node.js, Bun, Deno from the installed node_modules).
// PRs use a local registry and release smoke tests can use npm. Optionally
// runs inside a Docker image (for example Alpine/musl).

type Manager = 'npm' | 'pnpm' | 'yarn' | 'bun'
type Runtime = 'node' | 'bun' | 'deno'
type SmokeMode = 'native' | 'wasm' | 'omit-optional' | 'foreign'

const runtimeNames: ReadonlySet<string> = new Set(['node', 'bun', 'deno'])

const managerVersions = { pnpm: '12.26.0', yarn: '4.19.0' } as const
// Node.js 25+ no longer ships Corepack.
const corepackCommand = [
    'npm',
    'exec',
    '--yes',
    '--package=corepack@0.37.0',
    '--',
    'corepack',
]

interface SmokeOptions {
    index: string
    managers: Manager[]
    runtimes: Runtime[]
    expectTarget?: string | undefined
    dockerImage?: string
    mode: SmokeMode
    publicRegistry?: boolean
    esbuild?: boolean
}

function parseOptions(args: readonly string[]): SmokeOptions {
    const managers = flagValues(args, '--manager')
    const runtimes = flagValues(args, '--runtime')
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
    const modes = (['wasm', 'omit-optional', 'foreign'] as const).filter(
        (mode) => args.includes(`--${mode}`),
    )
    if (modes.length > 1) throw new Error('Select one smoke mode')
    const mode: SmokeMode = modes[0] ?? 'native'
    const needsTarget = mode === 'native' || mode === 'foreign'
    const expectTarget =
        flagValues(args, '--expect-target')[0] ??
        (needsTarget
            ? hostTargetName(
                  undefined,
                  undefined,
                  process.platform === 'linux' && linuxUsesMusl(),
              )
            : undefined)
    if (expectTarget !== undefined) nativeTargetByName(expectTarget)
    if (mode === 'foreign' && args.includes('--public'))
        throw new Error(
            'The foreign-platform check requires the local registry',
        )
    return {
        index: resolve(flagValues(args, '--index')[0] ?? 'packages/index.json'),
        managers,
        runtimes,
        expectTarget,
        dockerImage: flagValues(args, '--docker-image')[0],
        mode,
        publicRegistry: args.includes('--public'),
        esbuild: args.includes('--esbuild'),
    }
}

export function installCommand(
    manager: Manager,
    omitOptional = false,
): string[] {
    const omit = omitOptional ? ['--omit=optional'] : []
    switch (manager) {
        case 'npm':
            return ['npm', 'install', '--no-audit', '--no-fund', ...omit]
        case 'pnpm':
            return [
                ...corepackCommand,
                `pnpm@${managerVersions.pnpm}`,
                'install',
                ...(omitOptional ? ['--no-optional'] : []),
            ]
        case 'yarn':
            if (omitOptional)
                throw new Error(
                    'Use npm, pnpm or Bun to omit optional packages',
                )
            return [
                ...corepackCommand,
                `yarn@${managerVersions.yarn}`,
                'install',
            ]
        case 'bun':
            return ['bun', 'install', ...omit]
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
                    'enableGlobalCache: false',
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
    'const require = createRequire(new URL(entry))',
    "const manifest = JSON.parse(readFileSync(new URL('../package.json', entry), 'utf8'))",
    'if (manifest.version !== process.argv[2]) throw new Error(`Installed ${manifest.version}, expected ${process.argv[2]}`)',
    "const local = readdirSync(new URL('./native/', entry)).filter(file => file.endsWith('.node'))",
    'if (local.length) throw new Error(`Main package contains native binaries: ${local}`)',
    'const target = process.argv[3]',
    'const expected = `@rentnerkev/pdf-${target}`',
    'const bindings = new Map()',
    'for (const name of Object.keys(manifest.optionalDependencies)) {',
    '    try { bindings.set(name, require.resolve(name)) }',
    "    catch (error) { if (error.code !== 'MODULE_NOT_FOUND') throw error }",
    '}',
]

const imports = [
    "import { Buffer } from 'node:buffer'",
    "import { readFileSync, readdirSync } from 'node:fs'",
    "import { createRequire } from 'node:module'",
    "import process from 'node:process'",
]

const document =
    "const doc = { pages: [{ children: [{ t: 'text', text: 'Hello' }] }] }"
const pdfCheck =
    "if (Buffer.from(pdf.subarray(0, 5)).toString() !== '%PDF-') throw new Error('No PDF from the engine')"

/** Throws unless the progress updates in `updates` end with `done` of two pages. */
function progressDone(updates: string, engine: string): string {
    return `if (${updates}.at(-1)?.stage !== 'done' || ${updates}.at(-1).pages !== 2 || ${updates}.at(-1).fraction !== 1) throw new Error(\`${engine} ended its render progress with \${JSON.stringify(${updates}.at(-1))}\`)`
}

/**
 * Page export, merging, render progress and streaming with the engine in
 * `engine`: a PDF of two pages, its pages exported in another order and
 * turned, and merged with a page of the source into three pages.
 */
function pageWorkflows(engine: string): string[] {
    return [
        "const twoPages = { pages: [{ children: [{ t: 'text', text: 'One' }] }, { children: [{ t: 'text', text: 'Two' }] }] }",
        'const exportedPages = [{ pageIndex: 1, rotate: 90 }, 0]',
        'const updates = []',
        `const source = await ${engine}.render(twoPages, { onProgress: (update) => updates.push(update) })`,
        progressDone('updates', 'The engine'),
        `const streamed = Buffer.from(await new Response(${engine}.renderToStream(twoPages)).arrayBuffer())`,
        "if (Buffer.compare(streamed, source) !== 0) throw new Error('renderToStream() returned other bytes than render()')",
        `const exported = await ${engine}.exportPages(source, { pages: exportedPages })`,
        `const merged = await ${engine}.mergePdfs([exported, { pdf: source, pages: [1] }])`,
        '// Three pages: the third one exports, a fourth one does not exist.',
        `await ${engine}.exportPages(merged, { pages: [2] })`,
        `try { await ${engine}.exportPages(merged, { pages: [3] }); throw new Error('The merged PDF has more than three pages') } catch (error) { if (error.code !== 'INVALID_PAGE_SELECTION') throw error }`,
    ]
}

/** Throws unless `engine` exports and merges the bytes of `pageWorkflows`. */
function samePages(engine: string, name: string): string[] {
    return [
        `if (Buffer.compare(await ${engine}.exportPages(source, { pages: exportedPages }), exported) !== 0) throw new Error('${name} exported other bytes')`,
        `if (Buffer.compare(await ${engine}.mergePdfs([exported, { pdf: source, pages: [1] }]), merged) !== 0) throw new Error('${name} merged other bytes')`,
    ]
}

/**
 * The consumer project's `smoke.mjs`, run with each runtime. It imports
 * `process` and `Buffer`, which Deno does not provide as globals.
 */
export function smokeSource(mode: SmokeMode, strict = false): string {
    if (mode === 'native')
        return [
            ...imports,
            "import { createEngine } from '@rentnerkev/pdf'",
            ...rootEntryCheck,
            'const binary = bindings.get(expected)',
            'if (bindings.size !== 1 || !binary?.endsWith(`rentnerpdf.${target}.node`)) throw new Error(`Expected only ${expected}: ${[...bindings.keys()]}`)',
            ...(strict
                ? [
                      'let appResolution',
                      'try { appResolution = createRequire(import.meta.url).resolve(expected) }',
                      "catch (error) { if (error.code !== 'MODULE_NOT_FOUND') throw error }",
                      'if (appResolution) throw new Error(`Platform package is visible outside its owning package: ${appResolution}`)',
                  ]
                : []),
            document,
            "const engine = await createEngine({ backend: 'native' })",
            'const actual = engine.version',
            'const pdf = engine.renderSync(doc)',
            pdfCheck,
            'await engine.close()',
            'if (actual !== process.argv[2]) throw new Error(`Engine.version ${actual}, expected ${process.argv[2]}`)',
            "const auto = await createEngine({ backend: 'auto' })",
            "if (auto.backend !== 'native' || Buffer.compare(auto.renderSync(doc), pdf) !== 0) throw new Error('auto did not render the same native PDF')",
            'await auto.close()',
            '// The native binding of this platform writes the pages of WebAssembly.',
            "const native = await createEngine({ backend: 'native' })",
            ...pageWorkflows('native'),
            'await native.close()',
            "const wasmEngine = await createEngine({ backend: 'wasm' })",
            ...samePages('wasmEngine', 'WebAssembly'),
            'await wasmEngine.close()',
            'console.log(`native Engine.version ${actual}; installed ${expected}; pages exported and merged as with WebAssembly`)',
            '',
        ].join('\n')
    const fallback = mode === 'omit-optional' || mode === 'foreign'
    return [
        ...imports,
        "import { createEngine, createWorkerEngine, serveRenderWorker } from '@rentnerkev/pdf'",
        "import * as workerAlias from '@rentnerkev/pdf/worker'",
        "import { openPdf } from '@rentnerkev/pdf/viewer/core'",
        "if (typeof openPdf !== 'function') throw new Error('The React-free viewer API is missing')",
        ...rootEntryCheck,
        ...(fallback
            ? [
                  'if (bindings.size !== 0) throw new Error(`Unexpected optional packages: ${[...bindings.keys()]}`)',
                  "const auto = await createEngine({ backend: 'auto' })",
                  "if (auto.backend !== 'wasm') throw new Error('auto did not fall back to WebAssembly')",
                  'let rejected = false',
                  "try { await (await createEngine({ backend: 'native' })).close() }",
                  'catch (error) {',
                  "    if (target !== '-' && !error.message.includes(expected)) throw error",
                  '    rejected = true',
                  '}',
                  "if (!rejected) throw new Error('Forced native unexpectedly loaded')",
              ]
            : []),
        "if (workerAlias.createWorkerEngine !== createWorkerEngine || workerAlias.serveRenderWorker !== serveRenderWorker) throw new Error('@rentnerkev/pdf/worker is not an alias of the root exports')",
        "const wasm = readFileSync(require.resolve('@rentnerkev/pdf/wasm-binary'))",
        "if (wasm.readUInt32BE(0) !== 0x0061736d) throw new Error('missing WebAssembly header')",
        "const engine = await createEngine({ backend: 'wasm' })",
        'const actual = engine.version',
        'if (actual !== process.argv[2]) throw new Error(`Engine.version ${actual}, expected ${process.argv[2]}`)',
        document,
        'const pdf = engine.renderSync(doc)',
        pdfCheck,
        ...(fallback
            ? [
                  "if (Buffer.compare(auto.renderSync(doc), pdf) !== 0) throw new Error('auto and explicit WASM rendered different PDFs')",
                  'await auto.close()',
              ]
            : []),
        '// Page export, merging and render progress with WebAssembly.',
        ...pageWorkflows('engine'),
        '// The browser worker protocol over a MessageChannel.',
        'const channel = new MessageChannel()',
        'serveRenderWorker(channel.port2)',
        'const worker = await createWorkerEngine({ worker: channel.port1, wasmModule: new Uint8Array(wasm) })',
        'if (worker.version !== actual) throw new Error(`WorkerEngine.version ${worker.version}, expected ${actual}`)',
        'const fromWorker = await worker.render(doc)',
        ...samePages('worker', 'The worker engine'),
        'const workerUpdates = []',
        'await worker.render(twoPages, { onProgress: (update) => workerUpdates.push(update) })',
        progressDone('workerUpdates', 'The worker engine'),
        'await worker.close()',
        'channel.port2.close()',
        "if (Buffer.compare(fromWorker, pdf) !== 0) throw new Error('the worker engine rendered different bytes')",
        '// A closed engine refuses further renders.',
        'await engine.close()',
        "try { engine.renderSync({ pages: [] }); throw new Error('the closed engine rendered') } catch (error) { if (error.code !== 'ENGINE_CLOSED') throw error }",
        'console.log(`wasm Engine.version ${actual}, ${pdf.length} PDF bytes, worker engine identical; pages exported and merged`)',
        '',
    ].join('\n')
}

function writeProject(
    project: string,
    manager: Manager,
    registry: string,
    dependency: PackageIndexEntry,
    mode: SmokeMode,
): void {
    const versions = { [dependency.name]: dependency.version }
    writeFileSync(
        join(project, 'package.json'),
        `${JSON.stringify({ name: 'rentnerpdf-consumer', private: true, type: 'module', dependencies: versions }, null, 4)}\n`,
    )
    writeFileSync(
        join(project, 'smoke.mjs'),
        smokeSource(mode, manager === 'pnpm'),
    )
    const config = registryConfig(manager, registry)
    writeFileSync(join(project, config.file), config.content)
    if (manager === 'pnpm')
        writeFileSync(
            join(project, 'pnpm-workspace.yaml'),
            'nodeLinker: isolated\nhoist: false\nstoreDir: .pnpm-store\n',
        )
}

const environment = {
    ...process.env,
    COREPACK_ENABLE_DOWNLOAD_PROMPT: '0',
    COREPACK_ENABLE_STRICT: '0',
    YARN_ENABLE_IMMUTABLE_INSTALLS: 'false',
    RENTNERPDF_NATIVE_LIBRARY_PATH: '',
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
            env: {
                ...environment,
                BUN_INSTALL_CACHE_DIR: join(cwd, '.bun-cache'),
                npm_config_cache: join(cwd, '.npm-cache'),
            },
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
            '-e',
            'BUN_INSTALL_CACHE_DIR=/consumer/.bun-cache',
            '-e',
            'npm_config_cache=/consumer/.npm-cache',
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

/** Probe the shipped Deno ESM condition with the Node alternative removed. */
function denoResolverProbe(project: string): string {
    const require = createRequire(join(project, 'package.json'))
    const root = dirname(require.resolve(`${npmPackageName}/package.json`))
    const source = join(root, 'dist', 'native')
    const scope = parseJson(
        readFileSync(join(source, 'package.json'), 'utf8'),
        isRecord,
    )
    const specifier = '#rentnerpdf-native'
    const conditions = isRecord(scope.imports)
        ? scope.imports[specifier]
        : undefined
    if (
        !isRecord(conditions) ||
        conditions.deno !== './host.cjs' ||
        conditions.default !== './unavailable.mjs' ||
        Object.keys(conditions).indexOf('deno') >
            Object.keys(conditions).indexOf('node')
    )
        throw new Error(
            'Expected the dedicated Deno native resolver before node',
        )
    const { node: _node, ...denoConditions } = conditions
    const directory = join(project, 'deno-resolver')
    mkdirSync(directory)
    for (const file of ['host.cjs', 'unavailable.mjs'])
        copyFileSync(join(source, file), join(directory, file))
    writeFileSync(
        join(directory, 'package.json'),
        JSON.stringify({ ...scope, imports: { [specifier]: denoConditions } }),
    )
    const probe = join(directory, 'resolution.mjs')
    writeFileSync(
        probe,
        [
            `const actual = import.meta.resolve('${specifier}')`,
            "if (actual !== new URL('./host.cjs', import.meta.url).href) throw new Error(`Deno selected ${actual}`)",
            "console.log('Deno ESM selected the deno condition: host.cjs')",
            '',
        ].join('\n'),
    )
    return probe
}

async function consumerSmoke(options: SmokeOptions): Promise<void> {
    const entries = parseJson(
        readFileSync(options.index, 'utf8'),
        validPackageIndex,
    )
    const dependency = entries.find(({ name }) => name === npmPackageName)
    if (!dependency) throw new Error('No package to install')
    const { mode, expectTarget } = options
    const expectedPackage = `${npmPackageName}-${expectTarget}`
    const platformPackage = entries.find(({ name }) => name === expectedPackage)
    if (mode === 'native' && !options.publicRegistry && !platformPackage)
        throw new Error(`No staged tarball for ${expectedPackage}`)
    const available =
        mode === 'foreign'
            ? entries.filter(({ name }) => name !== expectedPackage)
            : entries
    if (mode === 'foreign' && available.length < 2)
        throw new Error(
            'Stage at least one foreign platform package for this check',
        )
    const registry = options.publicRegistry
        ? undefined
        : await startLocalRegistry(
              available,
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
                mode,
            )
            const install = installCommand(manager, mode === 'omit-optional')
            const repeat =
                manager === 'npm' && mode === 'native'
                    ? [['npm', 'ci', '--no-audit', '--no-fund']]
                    : []
            const commands = options.runtimes.map((runtime) => [
                ...runtimeCommand(runtime, mode !== 'native'),
                dependency.version,
                expectTarget ?? '-',
            ])
            if (options.esbuild) {
                commands.push(
                    [
                        'bun',
                        'x',
                        '--package',
                        'esbuild@0.28.2',
                        'esbuild',
                        'smoke.mjs',
                        '--bundle',
                        '--platform=node',
                        '--format=esm',
                        `--external:${npmPackageName}`,
                        '--outfile=smoke-bundle.mjs',
                    ],
                    [
                        'node',
                        'smoke-bundle.mjs',
                        dependency.version,
                        expectTarget ?? '-',
                    ],
                )
            }
            const downloadStart = registry?.downloads.length
            if (options.dockerImage) {
                if (options.runtimes.includes('deno'))
                    throw new Error('Run the Deno resolver probe on the host')
                const script = [install, ...repeat, ...commands]
                    .map((command) => command.join(' '))
                    .join(' && ')
                // eslint-disable-next-line no-await-in-loop -- managers and runtimes run one after another against one registry
                await runInDocker(options.dockerImage, project, script)
            } else {
                // eslint-disable-next-line no-await-in-loop -- managers and runtimes run one after another against one registry
                await run(install[0]!, install.slice(1), project)
                if (options.runtimes.includes('deno'))
                    // eslint-disable-next-line no-await-in-loop -- managers and runtimes run one after another against one registry
                    await run(
                        'deno',
                        ['run', '--allow-read', denoResolverProbe(project)],
                        project,
                    )
                for (const [program, ...args] of [...repeat, ...commands])
                    // eslint-disable-next-line no-await-in-loop -- the lockfile reinstall precedes rendering
                    await run(program!, args, project)
            }
            if (registry && mode !== 'wasm') {
                const fetched = [
                    ...new Set(registry.downloads.slice(downloadStart)),
                ]
                    .toSorted()
                    .join(', ')
                const expected = [dependency.file]
                if (mode === 'native' && platformPackage)
                    expected.push(platformPackage.file)
                const expectedDownloads = expected.toSorted().join(', ')
                if (fetched !== expectedDownloads)
                    throw new Error(
                        `Unexpected tarball downloads: ${fetched}, expected ${expectedDownloads}`,
                    )
                console.log(`Tarballs fetched: ${fetched}`)
            }
            console.log(
                `ok: ${manager} (${options.runtimes.join(', ')}) ${mode === 'native' ? expectTarget : mode}`,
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
