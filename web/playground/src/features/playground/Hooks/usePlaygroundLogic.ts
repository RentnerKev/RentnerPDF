import type { PdfFormValues } from '@rentnerkev/pdf/viewer'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { playgroundExamples } from '../../../config/examples.ts'
import { fetchAppSource } from '../../../lib/dev/app-files.ts'
import { keepForReload, takeFromReload } from '../../../lib/dev/session.ts'
import { describeProblems } from '../../../lib/document/describe.ts'
import { formatBytes, formatDuration } from '../../../lib/document/format.ts'
import type {
    KeyedProblemView,
    LabeledLocation,
} from '../../../lib/document/Types/problems.types.ts'
import type {
    EditorDiagnostic,
    EditorReveal,
} from '../../../lib/editor/Types/editor.types.ts'
import type {
    DocumentRenderState,
    DocumentSelection,
    PanelProblem,
    PlaygroundExample,
    PlaygroundLogicResult,
} from '../Types/playground.types.ts'
import { useDevServer } from './useDevServer.ts'
import { useDocumentRender } from './useDocumentRender.ts'

const editorDebounceMs = 400
const initialExample = playgroundExamples[0]

const statusLabel = {
    idle: 'Ready to render',
    loading: 'Compiling…',
    rendering: 'Rendering…',
    done: 'Rendered',
    failed: 'Failed',
} as const

function renderSummary({ status, stats }: DocumentRenderState): string {
    const label = statusLabel[status]
    if (stats === undefined) return label
    const pages = stats.pageCount === 1 ? 'page' : 'pages'
    return `${label} · ${stats.pageCount} ${pages} · ${formatBytes(stats.bytes)} · ${formatDuration(stats.milliseconds)} · ${stats.backend}`
}

function messageOf(error: unknown): string {
    return error instanceof Error ? error.message : String(error)
}

/** A problem for the panel: its location is a link when it can be shown. */
function panelProblem(
    view: KeyedProblemView,
    canReveal: (location: LabeledLocation) => boolean,
): PanelProblem {
    return {
        ...view,
        canReveal: view.location !== undefined && canReveal(view.location),
    }
}

async function fetchExample(
    file: string,
    signal: AbortSignal,
): Promise<string> {
    // Relative to the page, so the build works below any path.
    const response = await fetch(`examples/${file}`, { signal })
    if (!response.ok) {
        throw new Error(
            `Cannot load the example ${file} (HTTP ${response.status}).`,
        )
    }
    return response.text()
}

/** The picker's value of a selection. */
function selectionValue({ kind, id }: DocumentSelection): string {
    return `${kind}:${id}`
}

/** What a previous page kept across a development reload, if valid. */
interface KeptState {
    readonly selection: DocumentSelection
    /** The app file the editor showed, or the example's edited source. */
    readonly file?: string
    readonly source?: string
}

function readKept(value: unknown): KeptState | undefined {
    if (typeof value !== 'object' || value === null) return undefined
    const { selection, file, source } = value as Record<string, unknown>
    if (typeof selection !== 'object' || selection === null) return undefined
    const { kind, id } = selection as Record<string, unknown>
    if ((kind !== 'example' && kind !== 'app') || typeof id !== 'string') {
        return undefined
    }
    return {
        selection: { kind, id },
        ...(typeof file === 'string' ? { file } : {}),
        ...(typeof source === 'string' ? { source } : {}),
    }
}

// Read once per page load: React may run the mount effect twice.
const kept =
    process.env.PLAYGROUND_DEV === 'true'
        ? readKept(takeFromReload())
        : undefined

/** `invoice` for the example `invoice` or the app file `src/invoice.tsx`. */
function documentName(
    selection: DocumentSelection,
    appFile: string | undefined,
): string {
    return selection.kind === 'example'
        ? selection.id || 'document'
        : (/([^/]+?)(\.[^./]+)?$/.exec(appFile ?? '')?.[1] ?? 'document')
}

export function usePlaygroundLogic(): PlaygroundLogicResult {
    const [selection, setSelection] = useState<DocumentSelection>({
        kind: 'example',
        id: initialExample?.id ?? '',
    })
    const [exampleSource, setExampleSource] = useState('')
    const [browserPreview, setBrowserPreview] = useState(false)
    // Let the viewer export the current edits while the original link
    // would still point to the last unedited compiler output.
    const [edits, setEdits] = useState<{ url: string; values: PdfFormValues }>()
    const [source, setSource] = useState('')
    const [file, setFile] = useState(initialExample?.file ?? 'document.tsx')
    const [reveal, setReveal] = useState<EditorReveal | undefined>(undefined)
    const sourceRequest = useRef<AbortController | undefined>(undefined)
    const editedWhileLoading = useRef(false)
    const revealCount = useRef(0)
    const {
        state: render,
        handler: { handleCancel, handleSchedule },
    } = useDocumentRender()
    const isEdited = exampleSource !== '' && source !== exampleSource
    const readOnly = selection.kind === 'app'

    /** Aborts the previous source load and starts a new one. */
    const nextSourceRequest = useCallback((): AbortSignal => {
        sourceRequest.current?.abort()
        const controller = new AbortController()
        sourceRequest.current = controller
        return controller.signal
    }, [])

    const handleLoadExample = useCallback(
        (example: PlaygroundExample, keptSource?: string) => {
            handleCancel()
            const signal = nextSourceRequest()
            editedWhileLoading.current = false
            setSelection({ kind: 'example', id: example.id })
            setFile(example.file)
            setExampleSource('')
            // The previous document leaves the editor: typing while the
            // example loads edits the new document, not the old text.
            setSource(keptSource ?? '')
            setReveal(undefined)

            async function load() {
                let text: string
                try {
                    text = await fetchExample(example.file, signal)
                } catch (error) {
                    text = `// ${messageOf(error)}\n`
                }
                if (signal.aborted) return
                setExampleSource(text)
                if (editedWhileLoading.current) return
                const next = keptSource ?? text
                setSource(next)
                handleSchedule({
                    kind: 'source',
                    source: next,
                    file: example.file,
                })
            }
            void load()
        },
        [handleCancel, handleSchedule, nextSourceRequest],
    )

    /** Shows `shown`, one of the app file's sources, read-only. */
    const showAppSource = useCallback(
        (id: string, shown: string, line?: number) => {
            const signal = nextSourceRequest()
            async function load() {
                let text: string
                try {
                    text = await fetchAppSource(id, shown, signal)
                } catch (error) {
                    text = `// ${messageOf(error)}\n`
                }
                if (signal.aborted) return
                setSource(text)
                setFile(shown)
                if (line !== undefined) {
                    revealCount.current += 1
                    setReveal({ line, key: revealCount.current })
                }
            }
            void load()
        },
        [nextSourceRequest],
    )

    const handleLoadApp = useCallback(
        (id: string, shown: string) => {
            handleCancel()
            setSelection({ kind: 'app', id })
            setExampleSource('')
            setReveal(undefined)
            handleSchedule({ kind: 'app', id })
            showAppSource(id, shown)
        },
        [handleCancel, handleSchedule, showAppSource],
    )

    const {
        state: { appFiles, notice },
        handler: { handleDismissNotice },
    } = useDevServer({
        onAppFileChange: (id) => {
            if (selection.kind !== 'app' || selection.id !== id) return
            handleSchedule({ kind: 'app', id })
            showAppSource(id, file)
        },
        onReload: () =>
            keepForReload({
                selection,
                ...(selection.kind === 'app' ? { file } : {}),
                ...(selection.kind === 'example' && isEdited ? { source } : {}),
            }),
    })

    useEffect(() => {
        const keptExample =
            kept?.selection.kind === 'example'
                ? playgroundExamples.find(
                      (example) => example.id === kept.selection.id,
                  )
                : undefined
        if (kept?.selection.kind === 'app' && kept.file !== undefined) {
            handleLoadApp(kept.selection.id, kept.file)
        } else if (keptExample !== undefined) {
            handleLoadExample(keptExample, kept?.source)
        } else if (initialExample !== undefined) {
            handleLoadExample(initialExample)
        }
        return () => sourceRequest.current?.abort()
    }, [handleLoadApp, handleLoadExample])

    const documentOptions = useMemo(
        () => [
            ...playgroundExamples.map(({ id, title }) => ({
                value: selectionValue({ kind: 'example', id }),
                label: title,
                group: 'Examples',
            })),
            ...appFiles.map(({ id, file: label }) => ({
                value: selectionValue({ kind: 'app', id }),
                label,
                group: 'App files',
            })),
        ],
        [appFiles],
    )
    const handleSelectDocument = useCallback(
        (value: string) => {
            if (value === selectionValue(selection)) return
            const example = playgroundExamples.find(
                (entry) =>
                    selectionValue({ kind: 'example', id: entry.id }) === value,
            )
            if (example !== undefined) {
                handleLoadExample(example)
                return
            }
            const app = appFiles.find(
                (entry) =>
                    selectionValue({ kind: 'app', id: entry.id }) === value,
            )
            if (app !== undefined) handleLoadApp(app.id, app.file)
        },
        [selection, appFiles, handleLoadExample, handleLoadApp],
    )

    const handleSourceChange = useCallback(
        (next: string) => {
            editedWhileLoading.current = true
            setSource(next)
            if (selection.kind === 'example') {
                handleSchedule(
                    { kind: 'source', source: next, file },
                    editorDebounceMs,
                )
            }
        },
        [selection.kind, file, handleSchedule],
    )

    const handleReset = useCallback(() => {
        setSource(exampleSource)
        handleSchedule({ kind: 'source', source: exampleSource, file })
    }, [exampleSource, file, handleSchedule])

    // An app file's other sources load from the server, which reads only
    // the files of its bundle: not node_modules or JSON, for example.
    const { files: appSources, pdfUrl: renderPdfUrl } = render
    if (edits && edits.url !== renderPdfUrl) setEdits(undefined)

    const canReveal = useCallback(
        (location: LabeledLocation) =>
            location.file === file ||
            (selection.kind === 'app' &&
                appSources?.includes(location.file) === true),
        [appSources, file, selection.kind],
    )

    const handleReveal = useCallback(
        (location: LabeledLocation) => {
            if (location.file === file) {
                revealCount.current += 1
                setReveal({
                    line: location.line,
                    ...(location.column === undefined
                        ? {}
                        : { column: location.column }),
                    key: revealCount.current,
                })
            } else if (selection.kind === 'app' && canReveal(location)) {
                showAppSource(selection.id, location.file, location.line)
            }
        },
        [file, selection, canReveal, showAppSource],
    )

    const handleSelectPreview = useCallback((value: string) => {
        setBrowserPreview(value === 'browser')
    }, [])

    const handleFormChange = useCallback(
        (values: PdfFormValues) => {
            setEdits(
                renderPdfUrl && Object.keys(values).length
                    ? { url: renderPdfUrl, values }
                    : undefined,
            )
        },
        [renderPdfUrl],
    )

    const appFile = appFiles.find(
        (entry) => selection.kind === 'app' && entry.id === selection.id,
    )?.file
    const { problems: renderProblems } = render
    const problems = useMemo(
        () =>
            describeProblems(renderProblems).map((view) =>
                panelProblem(view, canReveal),
            ),
        [canReveal, renderProblems],
    )
    const diagnostics = useMemo(
        () =>
            problems.flatMap((view): EditorDiagnostic[] =>
                view.location?.file === file
                    ? [
                          {
                              line: view.location.line,
                              ...(view.location.column === undefined
                                  ? {}
                                  : { column: view.location.column }),
                              severity: view.tone,
                              message: `${view.label}: ${view.message}`,
                          },
                      ]
                    : [],
            ),
        [file, problems],
    )

    return {
        state: {
            documentOptions,
            documentValue: selectionValue(selection),
            browserPreview,
            formValues: edits?.values,
            source,
            file,
            readOnly,
            isEdited,
            render,
            renderSummary: renderSummary(render),
            problems,
            diagnostics,
            ...(reveal === undefined ? {} : { reveal }),
            ...(notice === undefined ? {} : { notice }),
            downloadName: `${documentName(selection, appFile)}.pdf`,
        },
        handler: {
            handleSelectDocument,
            handleSelectPreview,
            handleFormChange,
            handleSourceChange,
            handleReset,
            handleReveal,
            handleDismissNotice,
        },
    }
}
