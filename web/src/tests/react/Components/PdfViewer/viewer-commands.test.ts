import { expect, test } from 'bun:test'
import {
    viewerCommand,
    viewerToolbarOptions,
} from '../../../../react/Components/PdfViewer/viewer-commands.ts'

function key(
    name: string,
    modifiers: Partial<Parameters<typeof viewerCommand>[0]> = {},
) {
    return {
        key: name,
        altKey: false,
        ctrlKey: false,
        metaKey: false,
        shiftKey: false,
        ...modifiers,
    }
}

test('disabled toolbar options also disable their shortcuts', () => {
    const tools = viewerToolbarOptions({ navigation: false, search: false })
    expect(viewerCommand(key('PageDown'), tools, false, false)).toBeUndefined()
    expect(
        viewerCommand(key('f', { ctrlKey: true }), tools, false, false),
    ).toBeUndefined()
    expect(viewerCommand(key('r'), tools, false, false)).toBe('rotate')
    expect(
        viewerCommand(key('R', { shiftKey: true }), tools, false, false),
    ).toBe('rotate')
    expect(
        viewerCommand(key('f'), viewerToolbarOptions(false), false, false),
    ).toBeUndefined()
})

test('page exports follow the download option unless they are set', () => {
    expect(viewerToolbarOptions(undefined).exportPages).toBe(true)
    expect(viewerToolbarOptions({ print: false }).exportPages).toBe(true)
    expect(viewerToolbarOptions(false).exportPages).toBe(false)
    expect(viewerToolbarOptions({ download: false }).exportPages).toBe(false)
    expect(
        viewerToolbarOptions({ download: false, exportPages: true })
            .exportPages,
    ).toBe(true)
})

test('highlights and comments follow the download option unless they are set', () => {
    const tools = viewerToolbarOptions(undefined)
    expect(viewerCommand(key('h'), tools, false, false)).toBe('highlight')
    expect(viewerCommand(key('C'), tools, false, false)).toBe('comment')
    expect(viewerCommand(key('h'), tools, true, false)).toBeUndefined()
    const copy = key('c', { ctrlKey: true })
    expect(viewerCommand(copy, tools, false, false)).toBeUndefined()
    const reading = viewerToolbarOptions({ download: false })
    expect(viewerCommand(key('h'), reading, false, false)).toBeUndefined()
    expect(viewerCommand(key('c'), reading, false, false)).toBeUndefined()
    expect(
        viewerToolbarOptions({ download: false, annotations: true })
            .annotations,
    ).toBe(true)
})

test('the sidebar shortcut leaves editable viewer fields alone', () => {
    const tools = viewerToolbarOptions(undefined)
    expect(viewerCommand(key('b'), tools, false, false)).toBe('sidebar')
    expect(viewerCommand(key('b'), tools, true, false)).toBeUndefined()
    expect(
        viewerCommand(
            key('b'),
            viewerToolbarOptions({ sidebar: false }),
            false,
            false,
        ),
    ).toBeUndefined()
})

test('shortcuts leave editable inputs usable while keeping find navigation available', () => {
    const tools = viewerToolbarOptions(undefined)
    expect(viewerCommand(key('Home'), tools, false, false)).toBe('firstPage')
    expect(viewerCommand(key('Home'), tools, true, false)).toBeUndefined()
    expect(
        viewerCommand(key('+', { shiftKey: true }), tools, false, false),
    ).toBe('zoomIn')
    expect(
        viewerCommand(key('+', { shiftKey: true }), tools, true, false),
    ).toBeUndefined()
    expect(viewerCommand(key('f', { metaKey: true }), tools, true, false)).toBe(
        'search',
    )
    expect(viewerCommand(key('F3'), tools, true, true)).toBe('nextMatch')
    expect(
        viewerCommand(key('F3', { shiftKey: true }), tools, true, true),
    ).toBe('previousMatch')
    expect(viewerCommand(key('Escape'), tools, true, true)).toBe('closeSearch')
    expect(
        viewerCommand(
            key('p', { ctrlKey: true, shiftKey: true }),
            tools,
            false,
            false,
        ),
    ).toBeUndefined()
})
