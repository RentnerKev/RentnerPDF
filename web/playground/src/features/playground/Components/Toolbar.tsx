/** @jsxImportSource react */
import { formatBytes, formatDuration } from '../../../lib/format.ts'
import type { ToolbarProps } from '../Types/playground.ts'

const statusLabel = {
    loading: 'Loading…',
    rendering: 'Rendering…',
    done: 'Rendered',
    failed: 'Failed',
} as const

export function Toolbar({
    examples,
    exampleId,
    isEdited,
    render,
    downloadName,
    onSelectExample,
    onReset,
}: ToolbarProps) {
    const { stats } = render
    return (
        <header className="flex flex-wrap items-center gap-x-4 gap-y-2 border-b border-gray-200 px-4 py-2 dark:border-gray-800">
            <h1 className="text-base font-semibold">
                RentnerPDF Playground
                <span className="ml-2 rounded bg-amber-100 px-1.5 py-0.5 text-xs font-medium text-amber-800 dark:bg-amber-900 dark:text-amber-100">
                    alpha
                </span>
            </h1>
            <label className="flex items-center gap-2 text-sm">
                <span className="text-gray-600 dark:text-gray-400">
                    Example
                </span>
                <select
                    value={exampleId}
                    onChange={onSelectExample}
                    className="rounded border border-gray-300 bg-white px-2 py-1 dark:border-gray-700 dark:bg-gray-900"
                >
                    {examples.map((example) => (
                        <option key={example.id} value={example.id}>
                            {example.title}
                        </option>
                    ))}
                </select>
            </label>
            <button
                type="button"
                onClick={onReset}
                disabled={!isEdited}
                className="rounded border border-gray-300 px-2 py-1 text-sm enabled:hover:bg-gray-100 disabled:opacity-50 dark:border-gray-700 dark:enabled:hover:bg-gray-800"
            >
                Reset example
            </button>
            <p
                className="ml-auto text-sm text-gray-600 dark:text-gray-400"
                aria-live="polite"
            >
                {statusLabel[render.status]}
                {stats === undefined
                    ? ''
                    : ` · ${stats.pageCount} ${stats.pageCount === 1 ? 'page' : 'pages'} · ${formatBytes(stats.bytes)} · ${formatDuration(stats.milliseconds)} · ${stats.backend}`}
            </p>
            {render.pdfUrl === undefined ? null : (
                <a
                    href={render.pdfUrl}
                    download={downloadName}
                    className="rounded bg-teal-700 px-3 py-1 text-sm font-medium text-white hover:bg-teal-800"
                >
                    Download PDF
                </a>
            )}
        </header>
    )
}
