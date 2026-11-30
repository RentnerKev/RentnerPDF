import { existsSync } from 'node:fs'
import path from 'node:path'

/** Counters returned by the Rust decoders. */
export interface IrStats {
    readonly pages: number
    readonly nodes: number
    readonly textBytes: number
    readonly dataRows: number
    readonly assets: number
    /** Time spent decoding and normalizing inside Rust. */
    readonly rustMicros: number
}

/** Exports of the spike's Node-API module (`rpdf-spike-napi`). */
export interface SpikeAddon {
    parseMarkup(
        markup: Uint8Array,
        sideChannel: string,
        assets: Uint8Array[],
    ): IrStats
    parseMarkupToJson(
        markup: Uint8Array,
        sideChannel: string,
        assets: Uint8Array[],
    ): string
    decodeIrJson(json: string, assets: Uint8Array[]): IrStats
    decodeIrJsonToJson(json: string, assets: Uint8Array[]): string
}

const libraryNames: Record<string, string> = {
    win32: 'rpdf_spike_napi.dll',
    darwin: 'librpdf_spike_napi.dylib',
    linux: 'librpdf_spike_napi.so',
}

/** Default path of the release build, relative to the spike package root. */
export function defaultAddonPath(packageRoot = process.cwd()): string {
    const name = libraryNames[process.platform] ?? libraryNames.linux
    return path.resolve(
        packageRoot,
        '../../../core/target/spikes/react-integration/release',
        name as string,
    )
}

let cached: SpikeAddon | undefined

/**
 * Loads the cdylib directly with `process.dlopen` (works in Node.js and Bun
 * without copying it to a `.node` file). `RPDF_SPIKE_ADDON` overrides the path.
 */
export function loadAddon(): SpikeAddon {
    if (cached) return cached
    const file = process.env.RPDF_SPIKE_ADDON ?? defaultAddonPath()
    if (!existsSync(file)) {
        throw new Error(
            `Spike addon not found at ${file}; run \`bun run build:native\` first`,
        )
    }
    const module = { exports: {} as SpikeAddon }
    process.dlopen(module, file)
    cached = module.exports
    return cached
}
