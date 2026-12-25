/** @jsxImportSource react */
import {
    CustomSelect,
    type SelectClassNames,
    type SingleSelectProps,
} from '@rentnerkev/select'
import { CustomTooltip } from '@rentnerkev/tooltips'
import {
    BookOpen,
    ChartColumn,
    CodeXml,
    File,
    FileCode,
    FilePenLine,
    FileText,
    Globe,
    Monitor,
    Moon,
    ReceiptText,
    Sun,
    Table2,
    type LucideIcon,
} from 'lucide-react'
import type { ComponentPropsWithRef } from 'react'
import { useToolbarSelectLogic } from '../Hooks/useToolbarSelectLogic.ts'
import type { ToolbarSelectProps } from '../Types/playground.types.ts'

const icons: Readonly<Record<string, LucideIcon>> = {
    'example:invoice': ReceiptText,
    'example:form': FilePenLine,
    'example:report': ChartColumn,
    'example:data-table': Table2,
    'example:factories': CodeXml,
    viewer: FileText,
    browser: Globe,
    single: File,
    spread: BookOpen,
    auto: Monitor,
    light: Sun,
    dark: Moon,
}

const trigger =
    'cursor-pointer rounded-(--toolbar-radius) border border-(--toolbar-border) bg-(--toolbar-surface) text-sm font-medium text-(--toolbar-text) transition-colors hover:bg-(--toolbar-hover) focus-visible:ring-2 focus-visible:ring-(--toolbar-accent) aria-expanded:border-(--toolbar-accent)'

const selectClasses = {
    trigger: `${trigger} pl-3 pr-9`,
    trailing:
        'text-(--toolbar-muted) motion-safe:transition-transform group-has-aria-expanded:rotate-180',
    content:
        'rounded-(--toolbar-radius) border border-(--toolbar-border) bg-(--toolbar-surface) text-(--toolbar-text) shadow-xl',
    viewport: 'p-1',
    groupLabel:
        'px-2.5 py-1.5 text-xs font-semibold tracking-wide text-(--toolbar-muted) uppercase',
    option: 'min-h-9 rounded-md py-2 pl-2.5 pr-9 text-sm focus:bg-(--toolbar-hover) focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-(--toolbar-accent) aria-selected:bg-(--toolbar-selected) aria-selected:font-medium aria-selected:text-(--toolbar-accent)',
    optionIndicator: 'right-2.5 left-auto! text-(--toolbar-accent)',
} satisfies SelectClassNames

const compactClasses = {
    ...selectClasses,
    trigger: `${trigger} pl-2 pr-6`,
    trailing: `${selectClasses.trailing} right-1.5!`,
}

function Choice({
    value,
    label,
    labelClassName = 'whitespace-normal [overflow-wrap:anywhere]',
}: {
    value: string
    label: string
    labelClassName?: string
}) {
    const Icon = icons[value] ?? FileCode
    return (
        <span className="flex min-w-0 items-center gap-2">
            <Icon aria-hidden="true" size={16} className="shrink-0" />
            <span className={labelClassName}>{label}</span>
        </span>
    )
}

// CustomSelect forwards ARIA attributes to its button, but its wrapper receives the tooltip events.
function SelectTrigger({
    select,
    'aria-describedby': describedBy,
    ...triggerProps
}: ComponentPropsWithRef<'div'> & { select: SingleSelectProps }) {
    return (
        <div {...triggerProps}>
            <CustomSelect {...select} aria-describedby={describedBy} />
        </div>
    )
}

export function ToolbarSelect(props: ToolbarSelectProps) {
    const { state, setter, refs, handler } = useToolbarSelectLogic(props)
    return (
        <CustomTooltip
            content={state.tooltip}
            disableHoverableContent
            open={state.tooltipOpen}
            onOpenChange={handler.handleTooltipOpen}
        >
            <SelectTrigger
                ref={setter.setContainer}
                data-pdf-part={props.part}
                className={state.compact ? 'w-13' : props.className}
                select={{
                    'aria-label': props.label,
                    triggerRef: refs.trigger,
                    value: props.value,
                    onValueChange: props.onValueChange,
                    options: props.options,
                    searchable: false,
                    controlSize: 'sm',
                    contentWidth: 'content',
                    portalContainer: state.container,
                    classNames: state.compact ? compactClasses : selectClasses,
                    renderOption: (option) => <Choice {...option} />,
                    renderValue: ([option]) =>
                        option && (
                            <Choice
                                {...option}
                                labelClassName={
                                    state.compact ? 'sr-only' : 'truncate'
                                }
                            />
                        ),
                }}
            />
        </CustomTooltip>
    )
}
