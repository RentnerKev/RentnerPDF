import type { HotLike } from './Types/hot.types.ts'

/** Vite adds it to modules whose code has the text `import.meta.hot`. */
export const hot = (import.meta as unknown as { readonly hot?: HotLike }).hot
