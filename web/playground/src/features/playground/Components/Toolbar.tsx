/** @jsxImportSource react */
import { memo } from 'react'
import type { ToolbarProps } from '../Types/playground.ts'

export const Toolbar = memo(function Toolbar({
    examples,
    appFiles,
    documentValue,
    isEdited,
    renderSummary,
    pdfUrl,
    downloadName,
    onSelectDocument,
    browserPreview,
    onSelectPreview,
    onReset,
}: ToolbarProps) {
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
                    Document
                </span>
                <select
                    value={documentValue}
                    onChange={onSelectDocument}
                    className="max-w-[22rem] rounded border border-gray-300 bg-white px-2 py-1 dark:border-gray-700 dark:bg-gray-900"
                >
                    <optgroup label="Examples">
                        {examples.map((example) => (
                            <option
                                key={example.id}
                                value={`example:${example.id}`}
                            >
                                {example.title}
                            </option>
                        ))}
                    </optgroup>
                    {appFiles.length === 0 ? null : (
                        <optgroup label="App files">
                            {appFiles.map((entry) => (
                                <option
                                    key={entry.id}
                                    value={`app:${entry.id}`}
                                >
                                    {entry.file}
                                </option>
                            ))}
                        </optgroup>
                    )}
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
            <label className="flex items-center gap-2 text-sm">
                <span className="text-gray-600 dark:text-gray-400">
                    Preview
                </span>
                <select
                    value={browserPreview ? 'browser' : 'viewer'}
                    onChange={onSelectPreview}
                    className="rounded border border-gray-300 bg-white px-2 py-1 dark:border-gray-700 dark:bg-gray-900"
                >
                    <option value="viewer">RentnerPDF</option>
                    <option value="browser">Browser</option>
                </select>
            </label>
            <div className="ml-auto flex flex-wrap items-center gap-x-4 gap-y-2">
                <p
                    className="text-sm text-gray-600 dark:text-gray-400"
                    aria-live="polite"
                    data-testid="render-summary"
                >
                    {renderSummary}
                </p>
                {pdfUrl === undefined ? null : (
                    <a
                        href={pdfUrl}
                        download={downloadName}
                        className="rounded bg-teal-700 px-3 py-1 text-sm font-medium text-white hover:bg-teal-800"
                    >
                        Download PDF
                    </a>
                )}
            </div>
        </header>
    )
})
