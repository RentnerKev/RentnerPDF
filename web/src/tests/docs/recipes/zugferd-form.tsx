/** @jsxImportSource react */
// Snippet of docs/recipes/zugferd.md: a form that marks its wrong fields.
import type { Invoice, InvoiceInput } from '@rentnerkev/pdf'

interface FieldProps {
    readonly label: string
    readonly value: string
    readonly error: string | undefined
    readonly onChange: (value: string) => void
}

function Field({ label, value, error, onChange }: FieldProps) {
    return (
        <label>
            {label}
            <input
                value={value}
                aria-invalid={error !== undefined}
                onChange={(event) =>
                    onChange(String(Reflect.get(event.target, 'value')))
                }
            />
            {error}
        </label>
    )
}

interface InvoiceFormProps {
    readonly order: Omit<InvoiceInput, 'number' | 'issueDate'>
    readonly onCreate: (invoice: Invoice) => void
}

// #region form
import { createInvoice, type InvoiceIssue } from '@rentnerkev/pdf'
import { useState } from 'react'

export function InvoiceForm({ order, onCreate }: InvoiceFormProps) {
    const [draft, setDraft] = useState({ number: '', issueDate: '' })
    const [issues, setIssues] = useState<readonly InvoiceIssue[]>([])

    function errorAt(path: string) {
        return issues.find((issue) => issue.path === path)?.message
    }

    // Mistakes in `order`, which has no fields here.
    const others = issues.filter(({ path }) => !Object.hasOwn(draft, path))

    function create() {
        setIssues([])
        const invoice = createInvoice(
            { ...order, ...draft },
            { onError: (error) => setIssues(error.issues) },
        )
        if (invoice) onCreate(invoice)
    }

    // `Field` is the text field of your application.
    return (
        <form action={create}>
            <Field
                label="Number"
                value={draft.number}
                error={errorAt('number')}
                onChange={(number) => setDraft({ ...draft, number })}
            />
            <Field
                label="Date"
                value={draft.issueDate}
                error={errorAt('issueDate')}
                onChange={(issueDate) => setDraft({ ...draft, issueDate })}
            />
            {others.map(({ path, message }) => (
                <p key={`${path} ${message}`} role="alert">
                    {path}: {message}
                </p>
            ))}
            <button>Create invoice</button>
        </form>
    )
}
// #endregion form
