// The WebAssembly glue and module the `workerd` entry imports statically.
// `bun run build:wasm` generates them in `wasm/pkg`; where it has not run
// (the typecheck in CI), these declarations stand in for them.

declare module '*/wasm/pkg/rentnerpdf_wasm.js' {
    const glue: typeof import('../abi.ts')
    export = glue
}

/** A `.wasm` file that Workers bundlers import as a compiled module. */
declare module '*.wasm?module' {
    const module: import('./binding.types.ts').WasmCompiledModule
    export default module
}
