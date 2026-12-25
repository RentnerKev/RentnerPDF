// `@rentnerkev/pdf/vite`: the optional Vite plugin (D-23) for Vite-based
// server frameworks such as TanStack Start. It has no dependency on Vite or
// Nitro; both accept the plugin object as it is. Experimental: exempt from
// SemVer in 1.x until promoted.
export { rentnerPdf } from './vite/plugin.ts'
export type {
    RentnerPdfViteOptions,
    RentnerPdfVitePlugin,
} from './vite/Types/plugin.types.ts'
