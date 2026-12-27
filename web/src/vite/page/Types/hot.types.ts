/** The part of Vite's `import.meta.hot` that the page modules use. */
export interface HotLike {
    on(event: string, listener: () => void): void
    off(event: string, listener: () => void): void
}
