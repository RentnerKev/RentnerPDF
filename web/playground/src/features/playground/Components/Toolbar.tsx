/** @jsxImportSource react */
import {
    CircleAlert,
    CircleCheck,
    Download,
    FileCode2,
    LoaderCircle,
    RotateCcw,
} from 'lucide-react'
import { memo } from 'react'
import type { ToolbarProps } from '../Types/playground.types.ts'
import { ActionTooltip } from './ActionTooltip.tsx'
import { ToolbarSelect } from './ToolbarSelect.tsx'

const previewOptions = [
    { value: 'viewer', label: 'RentnerPDF' },
    { value: 'browser', label: 'Browser' },
] as const

const statusIcons = {
    idle: null,
    loading: <LoaderCircle className="motion-safe:animate-spin" />,
    rendering: <LoaderCircle className="motion-safe:animate-spin" />,
    done: <CircleCheck className="text-(--toolbar-accent)" />,
    failed: <CircleAlert className="text-red-600 dark:text-red-400" />,
}

export const Toolbar = memo(function Toolbar({
    documentOptions,
    documentValue,
    isEdited,
    renderSummary,
    status,
    pdfUrl,
    downloadName,
    onSelectDocument,
    browserPreview,
    onSelectPreview,
    onReset,
}: ToolbarProps) {
    return (
        <header className="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-3 gap-y-2 border-b border-gray-200 px-3 py-2.5 sm:grid-cols-[auto_1fr_auto] sm:px-4 min-[70rem]:flex dark:border-gray-800">
            <h1 className="flex items-center gap-2 text-base font-semibold tracking-tight">
                <FileCode2
                    aria-hidden="true"
                    className="size-8 rounded-lg bg-teal-700 p-1.5 text-white"
                />
                RentnerPDF Playground
            </h1>
            <div className="col-span-full row-start-2 flex min-w-0 items-center gap-2">
                <ToolbarSelect
                    label="Document"
                    className="min-w-0 flex-1 min-[70rem]:w-60"
                    options={documentOptions}
                    value={documentValue}
                    onValueChange={onSelectDocument}
                />
                <ActionTooltip label="Reset example" disabled={!isEdited}>
                    <button
                        type="button"
                        aria-label="Reset example"
                        onClick={onReset}
                        disabled={!isEdited}
                        className="inline-flex size-9 shrink-0 items-center justify-center rounded-(--toolbar-radius) text-(--toolbar-text) transition-colors enabled:cursor-pointer enabled:hover:bg-(--toolbar-hover) focus-visible:outline-(--toolbar-accent) disabled:opacity-40"
                    >
                        <RotateCcw aria-hidden="true" size={16} />
                    </button>
                </ActionTooltip>
                <ToolbarSelect
                    label="Preview"
                    className="w-40 max-sm:w-[42%]"
                    options={previewOptions}
                    value={browserPreview ? 'browser' : 'viewer'}
                    onValueChange={onSelectPreview}
                />
            </div>
            <p
                className="col-span-full row-start-3 flex items-center gap-1.5 text-xs text-gray-600 tabular-nums sm:col-span-1 sm:col-start-2 sm:row-start-1 sm:justify-end min-[70rem]:ml-auto dark:text-gray-400"
                aria-live="polite"
                data-testid="render-summary"
            >
                <span aria-hidden="true" className="*:size-4">
                    {statusIcons[status]}
                </span>
                {renderSummary}
            </p>
            {pdfUrl === undefined ? null : (
                <ActionTooltip label="Download PDF">
                    <a
                        href={pdfUrl}
                        download={downloadName}
                        className="col-start-2 row-start-1 inline-flex h-9 items-center gap-2 rounded-(--toolbar-radius) bg-teal-700 px-2.5 text-sm font-medium text-white transition-colors hover:bg-teal-800 focus-visible:outline-(--toolbar-accent) sm:col-start-3 sm:px-3"
                    >
                        <Download aria-hidden="true" size={16} />
                        <span className="max-sm:sr-only">Download PDF</span>
                    </a>
                </ActionTooltip>
            )}
        </header>
    )
})
