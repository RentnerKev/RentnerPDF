import type { TocEntryProps } from './Types/props.types.ts'
import { forwardUnknown } from './unknown-properties.ts'

/** The link, text and reference props shared by both runtimes and the factory. */
export function tocEntryParts(props: TocEntryProps) {
    const { target, format, label, className, ...attributes } = props
    return {
        link: {
            ...attributes,
            ...forwardUnknown('TocEntry', props),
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
