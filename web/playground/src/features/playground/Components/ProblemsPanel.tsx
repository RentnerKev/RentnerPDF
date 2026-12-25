/** @jsxImportSource react */
import { CustomTooltip } from '@rentnerkev/tooltips'
import type { ProblemsPanelProps } from '../Types/playground.types.ts'

const toneClass = {
    error: 'bg-red-100 text-red-800 dark:bg-red-950 dark:text-red-200',
    warning:
        'bg-amber-100 text-amber-800 dark:bg-amber-950 dark:text-amber-200',
    info: 'bg-sky-100 text-sky-800 dark:bg-sky-950 dark:text-sky-200',
} as const

export function ProblemsPanel({
    problems,
    notice,
    onReveal,
    onDismissNotice,
}: ProblemsPanelProps) {
    return (
        <section
            aria-label="Problems"
            className="max-h-[40%] shrink-0 overflow-auto border-t border-gray-200 text-sm dark:border-gray-800"
        >
            <h2 className="sticky top-0 bg-gray-50 px-4 py-1 text-xs font-semibold tracking-wide text-gray-600 uppercase dark:bg-gray-900 dark:text-gray-400">
                Problems ({problems.length})
            </h2>
            {notice === undefined ? null : (
                <div
                    role="alert"
                    className="flex items-start gap-3 border-b border-red-200 bg-red-50 px-4 py-2 text-red-800 dark:border-red-900 dark:bg-red-950 dark:text-red-200"
                >
                    <pre className="min-w-0 flex-1 overflow-x-auto text-xs whitespace-pre-wrap">
                        {`The playground could not be rebuilt; it keeps the last build.\n${notice}`}
                    </pre>
                    <button
                        type="button"
                        onClick={onDismissNotice}
                        className="rounded px-1.5 text-xs hover:bg-red-100 dark:hover:bg-red-900"
                    >
                        Dismiss
                    </button>
                </div>
            )}
            {problems.length === 0 ? (
                <p className="px-4 py-2 text-gray-500 dark:text-gray-400">
                    No errors, warnings or wrap diagnostics.
                </p>
            ) : (
                <ul className="divide-y divide-gray-100 dark:divide-gray-800">
                    {problems.map((view) => (
                        <li key={view.key} className="flex gap-3 px-4 py-2">
                            <span
                                className={`h-fit shrink-0 rounded px-1.5 py-0.5 font-mono text-xs ${toneClass[view.tone]}`}
                            >
                                {view.label}
                            </span>
                            <div className="min-w-0">
                                <p className="break-words">{view.message}</p>
                                {view.location ===
                                undefined ? null : view.canReveal ? (
                                    <CustomTooltip
                                        content="Show in the editor"
                                        side="top"
                                    >
                                        <button
                                            type="button"
                                            onClick={() => {
                                                if (
                                                    view.location !== undefined
                                                ) {
                                                    onReveal(view.location)
                                                }
                                            }}
                                            className="font-mono text-xs text-teal-700 underline decoration-dotted underline-offset-2 hover:text-teal-900 dark:text-teal-400 dark:hover:text-teal-200"
                                        >
                                            {view.location.label}
                                        </button>
                                    </CustomTooltip>
                                ) : (
                                    <p className="font-mono text-xs text-gray-500 dark:text-gray-400">
                                        {view.location.label}
                                    </p>
                                )}
                                {view.details.map((detail) => (
                                    <p
                                        key={detail}
                                        className="font-mono text-xs text-gray-500 dark:text-gray-400"
                                    >
                                        {detail}
                                    </p>
                                ))}
                                {view.stack === undefined ? null : (
                                    <pre className="mt-1 overflow-x-auto text-xs text-gray-500 dark:text-gray-400">
                                        {view.stack}
                                    </pre>
                                )}
                            </div>
                        </li>
                    ))}
                </ul>
            )}
        </section>
    )
}
