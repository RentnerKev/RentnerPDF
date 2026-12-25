import type { TocEntryProps } from './Types/props.types.ts'

/** The link, text and reference props shared by both runtimes and the factory. */
export function tocEntryParts({
    target,
    format,
    label,
    className,
    ...attributes
}: TocEntryProps) {
    return {
        link: {
            ...attributes,
            href: `#${target}`,
            className: [
                'flex flex-row justify-between gap-2 break-inside-avoid',
                className,
            ]
                .filter(Boolean)
                .join(' '),
        },
        label: { children: label, className: 'min-w-0' },
        number: { className: 'shrink-0' },
        reference: { target, format },
    }
}
