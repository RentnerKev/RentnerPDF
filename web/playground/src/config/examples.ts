import type { PlaygroundExample } from '../features/playground/Types/playground.types.ts'

export const playgroundExamples: readonly PlaygroundExample[] = [
    { id: 'invoice', title: 'Invoice (JSX)', file: 'invoice.tsx' },
    { id: 'form', title: 'Fillable form', file: 'form.tsx' },
    { id: 'report', title: 'Report with page templates', file: 'report.tsx' },
    { id: 'data-table', title: 'Data table, 500 rows', file: 'data-table.tsx' },
    { id: 'factories', title: 'Factories (no JSX)', file: 'factories.ts' },
]
