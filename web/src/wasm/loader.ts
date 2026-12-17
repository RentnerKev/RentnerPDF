// Loads the WebAssembly engine's TypeScript glue and its module.
// Glue sources in order: RENTNERPDF_WASM_PATH, then `wasm/pkg/` under
// `EngineOptions.assetBaseUrl` or the adjacent pkg directory from the local
// build or the published package.
import { assetUrl } from '../engine/asset-base.ts'

/** Values supplied by either the current glue or a same-IR override. */
export type RawWasmBinding = Omit<
    typeof import('./abi.ts'),
    'createWasmValues' | 'resetWasm'
> & {
    readonly resetWasm?: () => void
    readonly __wbg_reset_state?: () => void
}

/** Bundles with the typed value boundary include its adapter in the glue. */
export type WasmBinding = RawWasmBinding & {
    readonly createWasmValues?: typeof import('./values.ts').createWasmValues
}

/**
 * The compiled `rentnerpdf_wasm_bg.wasm`: its bytes, its URL or a compiled
 * `WebAssembly.Module` (Cloudflare Workers import `.wasm` files as one).
 * The module is typed as `object` so the package needs no DOM types.
 */
export type WasmModuleSource =
    Uint8Array | ArrayBuffer | URL | string | WasmCompiledModule

/** A compiled `WebAssembly.Module`. */
export type WasmCompiledModule = object

const moduleFile = 'rentnerpdf_wasm_bg.wasm'

let loading: Promise<WasmBinding> | undefined

/**
 * Uses a binding the caller instantiated (the `workerd` entry, from the
 * glue and module its bundle holds) instead of loading one from files or
 * URLs, unless a load already started. If it fails, the next call can
 * use another one.
 */
export function useBundledWasm(binding: Promise<WasmBinding>): void {
    loading ??= binding.catch((error: unknown) => {
        loading = undefined
        throw error
    })
}

const environmentPath = (): string | undefined =>
    globalThis.process?.env?.RENTNERPDF_WASM_PATH || undefined

/**
 * The glue `pkg/` holds: under `assetBaseUrl`, or next to this module. The
 * literal URL keeps it visible to server file tracers; `@vite-ignore`
 * keeps bundlers from copying it into client output (browsers use
 * `assetBaseUrl` or a copy step instead).
 */
const glueUrl = (assetBaseUrl?: string): string =>
    assetBaseUrl === undefined
        ? new URL(
              /* @vite-ignore */ './pkg/rentnerpdf_wasm.js',
              import.meta.url,
          ).href
        : assetUrl('wasm/pkg/rentnerpdf_wasm.js', assetBaseUrl).href

/** The module `pkg/` holds next to this one, with a literal URL like its glue. */
const bundledModuleUrl = (): URL =>
    new URL(/* @vite-ignore */ './pkg/rentnerpdf_wasm_bg.wasm', import.meta.url)

/**
 * Where the module of loaded glue is when the glue cannot find it itself:
 * Turbopack and webpack give the bundled files new names, and the glue drops
 * the query of `assetBaseUrl`.
 */
function moduleUrl(glue: string): string | undefined {
    if (glue === glueUrl()) return bundledModuleUrl().href
    return new URL(glue).search === ''
        ? undefined
        : assetUrl(moduleFile, glue).href
}

async function candidates(assetBaseUrl: string | undefined): Promise<string[]> {
    const path = environmentPath()
    // A configured filesystem override belongs to the host, so leave its
    // loader out of the browser's static dependency graph.
    const hostLoader = new URL(
        /* @vite-ignore */ './node-path.js',
        import.meta.url,
    )
    const fromEnvironment =
        path === undefined
            ? []
            : [
                  (
                      (await import(
                          /* turbopackIgnore: true */ /* webpackIgnore: true */
                          hostLoader.href
                      )) as typeof import('./node-path.ts')
                  ).wasmGlueUrl(path),
              ]
    return [...fromEnvironment, glueUrl(assetBaseUrl)]
}

/** Node.js and Bun read the module from disk because fetch cannot. */
async function readModule(url: string): Promise<Uint8Array> {
    const files = globalThis.process?.getBuiltinModule?.('fs')
    if (files === undefined) {
        throw new Error(
            'Loading WebAssembly from a file URL requires Node.js or Bun',
        )
    }
    return files.promises.readFile(
        url === glueUrl() ? bundledModuleUrl() : new URL(moduleFile, url),
    )
}

/** A `file:` URL given as the module, which fetch cannot load either. */
const fileUrlOf = (module: WasmModuleSource): URL | undefined => {
    if (module instanceof URL) {
        return module.protocol === 'file:' ? module : undefined
    }
    return typeof module === 'string' && module.startsWith('file:')
        ? new URL(module)
        : undefined
}

/** Node.js and Bun read a module given as a `file:` URL from disk. */
async function readFileModule(url: URL): Promise<Uint8Array> {
    const files = globalThis.process?.getBuiltinModule?.('fs')
    if (files === undefined) {
        throw new Error(
            'Loading WebAssembly from a file URL requires Node.js or Bun',
        )
    }
    return files.promises.readFile(url)
}

async function instantiate(
    module: WasmModuleSource | undefined,
    assetBaseUrl: string | undefined,
): Promise<WasmBinding> {
    const failures: unknown[] = []
    /* oxlint-disable no-await-in-loop -- try the next candidate only after a failed glue import */
    for (const url of await candidates(assetBaseUrl)) {
        const bytes =
            module === undefined && url.startsWith('file:')
                ? readModule(url)
                : undefined
        // The read overlaps the import. Surface its error only if this glue
        // loads, including when the read fails before the import finishes.
        void bytes?.catch(() => {})
        let binding: WasmBinding
        try {
            // Turbopack and webpack replace an import they cannot resolve by
            // an error unless they are told to leave it to the browser.
            binding = (await import(
                /* turbopackIgnore: true */ /* webpackIgnore: true */
                url
            )) as WasmBinding
        } catch (error) {
            failures.push(error)
            continue
        }
        const fileUrl = module === undefined ? undefined : fileUrlOf(module)
        const source =
            module === undefined
                ? ((await bytes) ?? moduleUrl(url))
                : fileUrl === undefined
                  ? module
                  : await readFileModule(fileUrl)
        // For HTTP URLs the glue fetches and instantiates its sibling module.
        if (source === undefined) await binding.default()
        else await binding.default({ module_or_path: source })
        return binding
    }
    /* oxlint-enable no-await-in-loop */
    throw new Error(
        'Cannot load the RentnerPDF WebAssembly engine. Install @rentnerkev/pdf or build the WebAssembly engine; browsers load dist/wasm/pkg from EngineOptions.assetBaseUrl. RENTNERPDF_WASM_PATH can point to rentnerpdf_wasm.js.',
        { cause: failures },
    )
}

/**
 * Loads and instantiates the WebAssembly engine once per JavaScript realm;
 * a failed load is retried on the next call. `module` and `assetBaseUrl`
 * (`EngineOptions.assetBaseUrl`, already resolved) only apply to the first
 * successful load.
 */
export function loadWasmBinding(
    module?: WasmModuleSource,
    assetBaseUrl?: string,
): Promise<WasmBinding> {
    loading ??= instantiate(module, assetBaseUrl).catch((error: unknown) => {
        loading = undefined
        throw error
    })
    return loading
}
