import type { ComponentProps } from 'react'

export function Field({
    label,
    ...input
}: ComponentProps<'input'> & { label: string }) {
    return (
        <label className="block text-sm">
            <span className="text-gray-600">{label}</span>
            <input
                {...input}
                className="mt-1 w-full rounded border border-gray-300 px-2 py-1.5"
            />
        </label>
    )
}
