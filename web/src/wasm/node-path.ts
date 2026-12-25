import { pathToFileURL } from 'node:url'

/** Resolves the local WASM glue override with the host's path rules. */
export function wasmGlueUrl(path: string): string {
    return pathToFileURL(path).href
}
