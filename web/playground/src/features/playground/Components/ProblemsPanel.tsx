/** @jsxImportSource react */
import type { ProblemsPanelProps } from '../Types/playground.ts'

const toneClass = {
    error: 'bg-red-100 text-red-800 dark:bg-red-950 dark:text-red-200',
    warning:
        'bg-amber-100 text-amber-800 dark:bg-amber-950 dark:text-amber-200',
    info: 'bg-sky-100 text-sky-800 dark:bg-sky-950 dark:text-sky-200',
} as const

export function ProblemsPanel({ problems }: ProblemsPanelProps) {
    return (
        <section
            aria-label="Problems"
            className="max-h-[40%] shrink-0 overflow-auto border-t border-gray-200 text-sm dark:border-gray-800"
        >
            <h2 className="sticky top-0 bg-gray-50 px-4 py-1 text-xs font-semibold tracking-wide text-gray-600 uppercase dark:bg-gray-900 dark:text-gray-400">
                Problems ({problems.length})
            </h2>
            {problems.length === 0 ? (
                <p className="px-4 py-2 text-gray-500 dark:text-gray-400">
                    No errors, warnings or wrap diagnostics.
                </p>
            ) : (
                <ul className="divide-y divide-gray-100 dark:divide-gray-800">
                    {problems.map((view, index) => (
                        <li key={index} className="flex gap-3 px-4 py-2">
                            <span
                                className={`h-fit shrink-0 rounded px-1.5 py-0.5 font-mono text-xs ${toneClass[view.tone]}`}
                            >
                                {view.label}
                            </span>
                            <div className="min-w-0">
                                <p className="break-words">{view.message}</p>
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
