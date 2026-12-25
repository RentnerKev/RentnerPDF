import {
    useId,
    useLayoutEffect,
    useRef,
    useState,
    type KeyboardEvent,
    type MouseEvent,
} from 'react'
import type { PdfViewerToolbarSelectProps } from '../Types/viewer.types.ts'
import { isComposing } from '../viewer-commands.ts'

// The package also typechecks without the DOM library.
interface PageEvent {
    readonly type: string
    readonly target: { contains?(node: unknown): boolean } | null
}

interface PageWindow {
    readonly innerWidth: number
    readonly innerHeight: number
    requestAnimationFrame(callback: () => void): number
    cancelAnimationFrame(frame: number): void
    addEventListener(
        type: string,
        listener: (event: PageEvent) => void,
        capture: true,
    ): void
    removeEventListener: PageWindow['addEventListener']
}

interface TriggerElement {
    readonly ownerDocument: { readonly defaultView: PageWindow | null }
    focus(): void
    getBoundingClientRect(): {
        readonly left: number
        readonly top: number
        readonly bottom: number
        readonly width: number
    }
}

interface MenuElement {
    readonly style: { minWidth: string; left: string; top: string }
    showPopover?(): void
    getBoundingClientRect(): {
        readonly width: number
        readonly height: number
    }
}

/** The space between the menu, its button and the edge of the window. */
const gap = 4

/** Keeps the menu at its button; returns how to stop that. */
function followButton(
    button: TriggerElement,
    popup: MenuElement,
    view: PageWindow,
    close: () => void,
): () => void {
    let frame = 0
    // No event tells that the toolbar moved, as it does when the page
    // count arrives, so the menu follows its button in every frame.
    function place() {
        frame = view.requestAnimationFrame(place)
        const box = button.getBoundingClientRect()
        popup.style.minWidth = `${box.width}px`
        const { width, height } = popup.getBoundingClientRect()
        const right = view.innerWidth - width - gap
        const below = box.bottom + gap
        const above = box.top - gap - height
        const top = below + height > view.innerHeight ? above : below
        popup.style.left = `${Math.max(gap, Math.min(box.left, right))}px`
        popup.style.top = `${Math.max(gap, top)}px`
    }
    place()

    // Scrolling can take the button out of sight.
    function handleMove({ type, target }: PageEvent) {
        if (type === 'resize' || target?.contains?.(button)) close()
    }
    view.addEventListener('scroll', handleMove, true)
    view.addEventListener('resize', handleMove, true)
    return () => {
        view.cancelAnimationFrame(frame)
        view.removeEventListener('scroll', handleMove, true)
        view.removeEventListener('resize', handleMove, true)
    }
}

/** The focus stays on the button, which names the active option. */
export function useViewerSelect({
    options,
    value,
    onValueChange,
}: PdfViewerToolbarSelectProps) {
    const id = useId()
    const trigger = useRef<HTMLButtonElement>(null)
    const menu = useRef<HTMLDivElement>(null)
    /** The option the keyboard acts on, while the menu is open. */
    const [active, setActive] = useState<number>()
    const isOpen = active !== undefined
    const selected = options.findIndex((option) => option.value === value)

    useLayoutEffect(() => {
        const button = trigger.current as unknown as TriggerElement | null
        const popup = menu.current as unknown as MenuElement | null
        if (!isOpen || button === null || popup === null) return
        // In the top layer neither the viewer nor its toolbar cuts it off.
        popup.showPopover?.()
        const view = button.ownerDocument.defaultView
        if (!view) return
        return followButton(button, popup, view, () => setActive(undefined))
    }, [isOpen])

    function close() {
        setActive(undefined)
    }
    function open() {
        setActive(Math.max(0, selected))
    }
    function choose(index: number) {
        close()
        const option = options[index]
        if (option && index !== selected) onValueChange(option.value)
    }

    function handleTrigger(event: MouseEvent) {
        // Safari leaves the focus where it was.
        ;(trigger.current as unknown as TriggerElement | null)?.focus()
        if (!isOpen) open()
        // Enter and Space click the button, too.
        else if (event.detail === 0) choose(active)
        else close()
    }

    function handleKey(event: KeyboardEvent) {
        const { key } = event
        if (event.ctrlKey || event.metaKey || isComposing(event)) return
        const last = options.length - 1
        if (key === 'ArrowDown' || key === 'ArrowUp') {
            const step = key === 'ArrowDown' ? 1 : -1
            if (!isOpen) open()
            // With Alt, the arrows open and close a select.
            else if (event.altKey) choose(active)
            else setActive(Math.min(last, Math.max(0, active + step)))
        } else if (event.altKey) return
        else if (key.length === 1 && key !== ' ') {
            // The next option that starts with the letter.
            const first = (active ?? selected) + 1
            const letter = key.toLocaleLowerCase()
            const found = options.findIndex((_, offset) =>
                options[
                    (first + offset) % options.length
                ]!.label.toLocaleLowerCase().startsWith(letter),
            )
            if (found < 0) return
            setActive((first + found) % options.length)
        } else if (!isOpen) return
        else if (key === 'Home') setActive(0)
        else if (key === 'End') setActive(last)
        else if (key === 'Escape') {
            // Closes neither the search nor a dialog around the viewer.
            event.stopPropagation()
            close()
        } else {
            // The focus moves on.
            if (key === 'Tab') choose(active)
            return
        }
        event.preventDefault()
    }

    return {
        state: { active, selected, id },
        handler: {
            handleTrigger,
            handleKey,
            handleClose: close,
            handleChoose: choose,
            handleActive: setActive,
            // Keeps the focus on the button.
            handleMenuPress: (event: MouseEvent) => event.preventDefault(),
        },
        refs: { trigger, menu },
    }
}
