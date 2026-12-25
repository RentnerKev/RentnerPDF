/** @jsxImportSource react */
import { expect, test } from 'bun:test'
import * as React from 'react'
import type { PdfViewerToolbarSelectProps } from '../../../../react/Components/PdfViewer/Types/viewer.types.ts'
import { ViewerSelect } from '../../../../react/Components/PdfViewer/Components/ViewerSelect.tsx'
import { viewerParts } from '../../../../react/Components/PdfViewer/viewer-styles.ts'
import {
    fire,
    screenOf,
    withReactRoot,
    type HostElement,
} from '../../client-root.ts'
import { partOf } from './viewer-screen.tsx'

// React exposes act() in its development build.
const clientTest = test.skipIf(process.env.NODE_ENV === 'production')

const options = [
    { value: 'auto', label: 'Auto' },
    { value: 'light', label: 'Light' },
    { value: 'dark', label: 'Dark' },
    { value: 'dim', label: 'Dim' },
]

interface SelectScreen {
    readonly container: HostElement
    readonly trigger: HostElement
    /** What the select has reported so far. */
    readonly chosen: readonly string[]
    readonly press: (
        key: string,
        modifiers?: Readonly<Record<string, unknown>>,
    ) => Promise<Event>
    /** The options with what marks them, or nothing without a menu. */
    readonly menu: () => readonly string[]
}

async function withSelect(
    run: (screen: SelectScreen) => Promise<void>,
): Promise<void> {
    const chosen: string[] = []
    const part = viewerParts({ select: 'trigger', selectOption: 'option' })
    function Select() {
        const [value, setValue] = React.useState('light')
        const select: PdfViewerToolbarSelectProps = {
            part: 'themeSelect',
            label: 'Theme',
            options,
            value,
            onValueChange: (next) => {
                chosen.push(next)
                setValue(next)
            },
        }
        return <ViewerSelect part={part} select={select} />
    }
    await withReactRoot(async (root, container) => {
        await React.act(async () => root.render(<Select />))
        const trigger = screenOf(container).get('Theme')
        await run({
            container,
            trigger,
            chosen,
            press: (key, modifiers) =>
                fire(trigger, 'keydown', { key, ...modifiers }),
            menu: () =>
                container
                    .findAll(
                        (element) => element.getAttribute('role') === 'option',
                    )
                    .map((option) => {
                        const isActive =
                            option.getAttribute('data-active') === 'true'
                        // The button names the active option to screen readers.
                        expect(
                            trigger.getAttribute('aria-activedescendant') ===
                                option.getAttribute('id'),
                        ).toBe(isActive)
                        const isSelected =
                            option.getAttribute('aria-selected') === 'true'
                        return `${isActive ? '>' : ''}${option.textContent}${isSelected ? '*' : ''}`
                    }),
        })
    })
}

function click(element: HostElement, detail = 1) {
    return fire(element, 'click', { detail })
}

clientTest('chooses an option with the mouse', async () => {
    await withSelect(async ({ container, trigger, chosen, menu }) => {
        expect(trigger.textContent).toBe('Light')
        expect(trigger.getAttribute('class')).toBe('trigger')
        expect(trigger.getAttribute('aria-expanded')).toBe('false')
        expect(trigger.getAttribute('aria-controls')).toBeUndefined()
        expect(menu()).toEqual([])

        await click(trigger)
        expect(menu()).toEqual(['Auto', '>Light*', 'Dark', 'Dim'])
        expect(trigger.ownerDocument.activeElement).toBe(trigger)
        expect(trigger.getAttribute('aria-expanded')).toBe('true')
        const list = partOf(container, 'selectMenu')
        expect(trigger.getAttribute('aria-controls')).toBe(
            list.getAttribute('id'),
        )
        expect(list.children.map((o) => o.getAttribute('class'))).toEqual(
            options.map(() => 'option'),
        )
        // A press on the menu leaves the focus on the button.
        const press = await fire(list, 'mousedown')
        expect(press.defaultPrevented).toBe(true)

        await fire(list.children[2]!, 'mousemove')
        expect(menu()).toEqual(['Auto', 'Light*', '>Dark', 'Dim'])
        // The second click on the button only closes the menu.
        await click(trigger)
        expect(menu()).toEqual([])
        expect(chosen).toEqual([])

        await click(trigger)
        await click(partOf(container, 'selectMenu').children[2]!)
        expect(menu()).toEqual([])
        expect(trigger.textContent).toBe('Dark')
        expect(chosen).toEqual(['dark'])
        // The same choice again is no change.
        await click(trigger)
        await click(partOf(container, 'selectMenu').children[2]!)
        expect(chosen).toEqual(['dark'])
    })
})

clientTest('chooses an option with the keyboard', async () => {
    await withSelect(async ({ trigger, chosen, press, menu }) => {
        const open = await press('ArrowDown')
        expect(open.defaultPrevented).toBe(true)
        expect(menu()).toEqual(['Auto', '>Light*', 'Dark', 'Dim'])
        await press('ArrowDown')
        expect(menu()).toEqual(['Auto', 'Light*', '>Dark', 'Dim'])
        await press('End')
        await press('ArrowDown')
        expect(menu()).toEqual(['Auto', 'Light*', 'Dark', '>Dim'])
        await press('Home')
        await press('ArrowUp')
        expect(menu()).toEqual(['>Auto', 'Light*', 'Dark', 'Dim'])

        // The browser turns Enter and Space into a click.
        const enter = await press('Enter')
        expect(enter.defaultPrevented).toBe(false)
        await click(trigger, 0)
        expect(menu()).toEqual([])
        expect(chosen).toEqual(['auto'])

        await press('ArrowUp')
        await press('End')
        const escape = await press('Escape')
        expect(escape.defaultPrevented).toBe(true)
        expect(menu()).toEqual([])
        expect(chosen).toEqual(['auto'])
        // Without a menu, the keys belong to the viewer.
        for (const key of ['Escape', 'Home', 'Tab'])
            // eslint-disable-next-line no-await-in-loop -- One key after the other.
            expect((await press(key)).defaultPrevented).toBe(false)

        // Alt and an arrow open and close the menu, other keys with Alt
        // belong to the browser.
        await press('ArrowDown', { altKey: true })
        expect(menu()).toEqual(['>Auto*', 'Light', 'Dark', 'Dim'])
        const home = await press('End', { altKey: true })
        expect(home.defaultPrevented).toBe(false)
        expect(menu()).toEqual(['>Auto*', 'Light', 'Dark', 'Dim'])
        await press('ArrowDown')
        await press('ArrowUp', { altKey: true })
        expect(menu()).toEqual([])
        expect(chosen).toEqual(['auto', 'light'])

        // Tab takes the option along to the next control.
        await press('ArrowDown')
        await press('End')
        const tab = await press('Tab')
        expect(tab.defaultPrevented).toBe(false)
        expect(menu()).toEqual([])
        expect(chosen).toEqual(['auto', 'light', 'dim'])
    })
})

clientTest('goes to the next option with a letter', async () => {
    await withSelect(async ({ chosen, press, menu }) => {
        const letter = await press('d')
        expect(letter.defaultPrevented).toBe(true)
        expect(menu()).toEqual(['Auto', 'Light*', '>Dark', 'Dim'])
        await press('D')
        expect(menu()).toEqual(['Auto', 'Light*', 'Dark', '>Dim'])
        await press('d')
        expect(menu()).toEqual(['Auto', 'Light*', '>Dark', 'Dim'])
        for (const [key, modifiers] of [
            ['x'],
            ['d', { ctrlKey: true }],
            // Alt and D is the address bar in some browsers.
            ['d', { altKey: true }],
            ['a', { isComposing: true }],
        ] as const)
            // eslint-disable-next-line no-await-in-loop -- One key after the other.
            expect((await press(key, modifiers)).defaultPrevented).toBe(false)
        expect(menu()).toEqual(['Auto', 'Light*', '>Dark', 'Dim'])
        expect(chosen).toEqual([])
    })
})

clientTest('closes when the focus or the button moves', async () => {
    await withSelect(async ({ container, trigger, chosen, menu }) => {
        let nextFrame: (() => void) | undefined
        const view = Object.assign(new EventTarget(), {
            requestAnimationFrame: (callback: () => void) => {
                nextFrame = callback
                return 1
            },
            cancelAnimationFrame: () => {
                nextFrame = undefined
            },
            innerWidth: 400,
            innerHeight: 300,
            document: trigger.ownerDocument,
            HTMLIFrameElement: Object,
        })
        Object.assign(trigger.ownerDocument, { defaultView: view })
        function move(left: number, top: number) {
            return Object.assign(trigger, {
                getBoundingClientRect: () => ({
                    left,
                    top,
                    bottom: top + 32,
                    width: 90,
                }),
            })
        }
        function placed() {
            const { style } = partOf(container, 'selectMenu')
            return [style.left, style.top, style.minWidth]
        }
        async function place(left: number, top: number) {
            move(left, top)
            await click(trigger)
            return placed()
        }
        function send(type: string, target: object) {
            const event = new Event(type)
            Object.defineProperty(event, 'target', { value: target })
            return React.act(async () => void view.dispatchEvent(event))
        }

        // The menu of the test page measures nothing itself.
        expect(await place(20, 10)).toEqual(['20px', '46px', '90px'])
        // The menu follows a button that moves without an event.
        move(60, 20)
        nextFrame!()
        expect(placed()).toEqual(['60px', '56px', '90px'])
        expect(nextFrame).toBeDefined()
        await fire(trigger, 'focusout')
        expect(menu()).toEqual([])
        expect(nextFrame).toBeUndefined()

        // It stays in the window and goes above the button without room below.
        expect(await place(398, 290)).toEqual(['396px', '286px', '90px'])
        await send('scroll', { contains: () => false })
        await send('scroll', {})
        expect(menu()).toHaveLength(4)
        await send('scroll', { contains: (node: unknown) => node === trigger })
        expect(menu()).toEqual([])

        expect(await place(-50, 10)).toEqual(['4px', '46px', '90px'])
        await send('resize', view)
        expect(menu()).toEqual([])
        expect(chosen).toEqual([])
    })
})
