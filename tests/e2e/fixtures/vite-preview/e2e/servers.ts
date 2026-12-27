// The servers of the browser tests, for `playwright.config.ts` and the tests.

/** The build at the root of its server, which almost every test uses. */
export const previewPort = Number(process.env.PREVIEW_PORT ?? '4173')

/** The `base` of the other two servers. */
export const base = '/app/'

/** Another build with that `base`, in `dist-app`. */
export const basePort = Number(process.env.BASE_PORT ?? '4174')

/** `vite dev` with that `base`. */
export const devPort = Number(process.env.DEV_PORT ?? '4175')

export function origin(port: number): string {
    return `http://127.0.0.1:${port}`
}
