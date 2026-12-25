/**
 * Drives the Tailwind CSS language server (the engine of the VS Code
 * extension) against a project and checks completions and hovers.
 */
import { mkdir } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { pathToFileURL } from 'node:url'

import { LspClient } from '../lsp/client.ts'
import type {
    CompletionItem,
    CompletionResult,
    HoverResult,
    Position,
    PublishDiagnosticsParams,
} from '../lsp/Types/lsp.types.ts'
import type {
    CompletionReport,
    ScenarioProject,
    ScenarioReport,
} from './Types/intellisense.types.ts'

/**
 * Editor settings: the extension defaults plus `cn`/`clsx`/`twMerge` as
 * class functions and the RentnerPDF table props as class attributes.
 */
const settings = {
    editor: { tabSize: 4 },
    tailwindCSS: {
        classFunctions: ['cn', 'clsx', 'twMerge'],
        classAttributes: [
            'class',
            'className',
            'ngClass',
            'class:list',
            'rowClassName',
            'headerClassName',
        ],
        experimental: { configFile: null, classRegex: [] },
        files: { exclude: ['**/.git/**', '**/node_modules/**'] },
    },
}

function positionOf(text: string, offset: number): Position {
    const before = text.slice(0, offset)
    const line = before.split('\n').length - 1
    return { line, character: offset - (before.lastIndexOf('\n') + 1) }
}

function items(result: CompletionResult): readonly CompletionItem[] {
    if (result === null) {
        return []
    }
    return 'items' in result ? result.items : result
}

function hoverText(result: HoverResult | null): string {
    if (!result) {
        return ''
    }
    const contents = result.contents
    if (typeof contents === 'string') {
        return contents
    }
    if (Array.isArray(contents)) {
        return contents
            .map((part) => (typeof part === 'string' ? part : part.value))
            .join('\n')
    }
    return (contents as { value: string }).value
}

/** Removes markers and remembers their offsets. */
function preparedProbe(project: ScenarioProject) {
    let text = project.probeTemplate
    const offsets = new Map<string, number>()
    for (const { marker } of project.completions) {
        const offset = text.indexOf(marker)
        offsets.set(marker, offset)
        text = text.slice(0, offset) + text.slice(offset + marker.length)
    }
    return { text, offsets }
}

export async function runScenario(
    project: ScenarioProject,
    setupMs: number,
    serverBin: string,
): Promise<ScenarioReport> {
    const { text, offsets } = preparedProbe(project)
    const probeFile = join(project.root, project.probePath)
    await mkdir(dirname(probeFile), { recursive: true })
    await Bun.write(probeFile, text)
    const uri = pathToFileURL(probeFile).href
    const rootUri = pathToFileURL(project.root).href

    const client = new LspClient(
        ['node', serverBin, '--stdio'],
        project.root,
        (method, params) => {
            if (method === 'workspace/configuration') {
                const { items: requested } = params as {
                    items: { section?: string }[]
                }
                return requested.map(({ section }) =>
                    section === 'editor'
                        ? settings.editor
                        : settings.tailwindCSS,
                )
            }
            return null
        },
    )
    const diagnostics: string[] = []
    client.on('textDocument/publishDiagnostics', (params) => {
        const published = params as PublishDiagnosticsParams
        if (published.uri.toLowerCase() === uri.toLowerCase()) {
            diagnostics.splice(
                0,
                diagnostics.length,
                ...published.diagnostics.map(
                    (diagnostic) =>
                        `${diagnostic.code ?? ''}: ${diagnostic.message}`,
                ),
            )
        }
    })

    try {
        await client.request('initialize', {
            processId: process.pid,
            rootUri,
            workspaceFolders: [{ uri: rootUri, name: project.name }],
            capabilities: {
                workspace: { configuration: true, workspaceFolders: true },
                textDocument: {
                    completion: {
                        completionItem: { documentationFormat: ['markdown'] },
                    },
                    hover: { contentFormat: ['markdown', 'plaintext'] },
                    publishDiagnostics: {},
                },
            },
        })
        client.notify('initialized', {})
        client.notify('textDocument/didOpen', {
            textDocument: {
                uri,
                languageId: 'typescriptreact',
                version: 1,
                text,
            },
        })

        const started = performance.now()
        function complete(marker: string) {
            return client.request<CompletionResult>('textDocument/completion', {
                textDocument: { uri },
                position: positionOf(text, offsets.get(marker) ?? 0),
            })
        }
        // The server indexes the project after `initialized`; poll until ready.
        const firstMarker = project.completions[0]?.marker ?? ''
        async function waitForProject(): Promise<void> {
            const ready = items(await complete(firstMarker)).length > 0
            if (!ready && performance.now() - started < 90_000) {
                await Bun.sleep(500)
                await waitForProject()
            }
        }
        await waitForProject()
        const firstCompletionMs = Math.round(performance.now() - started)

        const completions: CompletionReport[] = await Promise.all(
            project.completions.map(async (expectation) => {
                const labels = new Set(
                    items(await complete(expectation.marker)).map(
                        (item) => item.label,
                    ),
                )
                return {
                    marker: expectation.marker,
                    total: labels.size,
                    missing: expectation.labels.filter(
                        (label) => !labels.has(label),
                    ),
                }
            }),
        )

        const hovers = await Promise.all(
            project.hovers.map(async (expectation) => {
                const offset = text.indexOf(expectation.className) + 1
                const result = await client.request<HoverResult | null>(
                    'textDocument/hover',
                    {
                        textDocument: { uri },
                        position: positionOf(text, offset),
                    },
                )
                const content = hoverText(result)
                return {
                    className: expectation.className,
                    ok: content.includes(expectation.contains),
                    text: content.trim(),
                }
            }),
        )
        // Give the server a moment to publish diagnostics for the open file.
        await Bun.sleep(1_000)

        const ok =
            completions.every(
                (report) => report.total > 0 && report.missing.length === 0,
            ) && hovers.every((hover) => hover.ok)
        return {
            name: project.name,
            setupMs,
            firstCompletionMs,
            completions,
            hovers,
            diagnostics: [...diagnostics],
            ok,
        }
    } catch (error) {
        console.error(client.stderr.join('').slice(-4_000))
        throw error
    } finally {
        await client.dispose()
    }
}
