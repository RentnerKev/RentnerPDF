import { pathToFileURL } from 'node:url'

/** Resolves the local WASM glue override with the host's path rules. */
export const wasmGlueUrl = (path: string): string => pathToFileURL(path).href
