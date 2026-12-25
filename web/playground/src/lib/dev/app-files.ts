import type { AppFileBuild, AppFileSummary } from './Types/dev-server.types.ts'

// The page's side of the development server's app file preview
// (`bun run playground:dev -- --file <path>`).

const appFiles = '/api/app-files'

async function read(url: string, signal?: AbortSignal): Promise<Response> {
    const response = await fetch(url, signal === undefined ? {} : { signal })
    if (!response.ok) {
        throw new Error(
            `The playground server answered ${url} with HTTP ${response.status}.`,
        )
    }
    return response
}

/** The app files the development server previews. */
export async function listAppFiles(
    signal?: AbortSignal,
): Promise<AppFileSummary[]> {
    return (await (await read(appFiles, signal)).json()) as AppFileSummary[]
}

/** The latest build of an app file. */
export async function fetchAppFileBuild(
    id: string,
    signal?: AbortSignal,
): Promise<AppFileBuild> {
    const url = `${appFiles}/${encodeURIComponent(id)}`
    return (await (await read(url, signal)).json()) as AppFileBuild
}

/** The source of `file`, one of the app file's bundled files. */
export async function fetchAppSource(
    id: string,
    file: string,
    signal?: AbortSignal,
): Promise<string> {
    const url = `${appFiles}/${encodeURIComponent(id)}/source?${new URLSearchParams({ file })}`
    return (await read(url, signal)).text()
}
