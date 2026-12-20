import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const [enginePath, viewerPath, layoutPath] = process.argv.slice(2)
assert.ok(
    enginePath && viewerPath && layoutPath,
    'Pass the engine, PDF and layout WASM files',
)
const engine = new WebAssembly.Module(readFileSync(enginePath))
const viewer = new WebAssembly.Module(readFileSync(viewerPath))
const layout = new WebAssembly.Module(readFileSync(layoutPath))

// Each binary must export just its own entry points.
const names = WebAssembly.Module.exports(engine).map(({ name }) => name)
assert.ok(names.includes('rpdf_abi_version'))
assert.ok(!names.some((name) => name.startsWith('rpdf_viewer_')))
for (const module of [viewer, layout]) {
    assert.deepEqual(WebAssembly.Module.imports(module), [])
    const entries = WebAssembly.Module.exports(module).map(({ name }) => name)
    assert.ok(
        entries.every(
            (name) =>
                !name.startsWith('rpdf_') || name.startsWith('rpdf_viewer_'),
        ),
    )
    assert.ok(entries.includes('rpdf_viewer_outline'))
    assert.ok(entries.includes('rpdf_viewer_take_missing'))
    for (const name of [
        'open',
        'password',
        'is_encrypted',
        'form_font',
        'annotations',
        'invoice',
        'form_text',
        'release_form',
        'render_transparent',
        'fill',
        'missing_fonts',
        'standard_font',
    ]) {
        assert.equal(entries.includes('rpdf_viewer_' + name), module === viewer)
    }
    for (const name of [
        'open_layout',
        'add_asset',
        'add_font',
        'add_font_fallback',
        'shape',
    ]) {
        assert.equal(entries.includes('rpdf_viewer_' + name), module === layout)
    }
}
const { exports } = new WebAssembly.Instance(viewer)
function call(name: string, ...args: number[]): number {
    const operation = exports[`rpdf_viewer_${name}`]
    assert.equal(typeof operation, 'function')
    return (operation as (...args: number[]) => number)(...args)
}

assert.equal(call('abi_version'), 5)
const pdf = readFileSync('fixtures/pdf/letterhead.pdf')
const pointer = call('input', pdf.length)
assert.ok(pointer > 0)
const { memory } = exports
assert.ok(memory instanceof WebAssembly.Memory)
new Uint8Array(memory.buffer, pointer, pdf.length).set(pdf)
assert.equal(call('open'), 0)
assert.equal(call('is_encrypted'), 0)
assert.equal(call('outline'), 0)
assert.ok(call('content_len') >= 2)
call('release_content')
assert.equal(call('page_count'), 1)
assert.equal(call('render', 0, 1), 0)
const frame = call('frame_ptr')
const length = call('frame_width') * call('frame_height') * 4
assert.ok(frame > 0 && length > 0)
assert.ok(
    new Uint8Array(memory.buffer, frame, length).some((byte) => byte !== 255),
)
call('release_frame')
assert.equal(call('frame_ptr'), 0)
// The letterhead embeds its fonts. A substitute stays with the document.
assert.equal(call('missing_fonts'), 0)
const font = readFileSync('web/src/fonts/standard/FoxitSans.pfb')
const fontPointer = call('input', font.length)
assert.ok(fontPointer > 0)
new Uint8Array(memory.buffer, fontPointer, font.length).set(font)
assert.equal(call('standard_font', 0), 0)
assert.equal(call('missing_fonts'), 0)
assert.equal(call('page_content', 0), 0)
const contentPtr = call('content_ptr')
const contentLength = call('content_len')
assert.ok(contentPtr > 0 && contentLength > 0)
const content = JSON.parse(
    new TextDecoder().decode(
        new Uint8Array(memory.buffer, contentPtr, contentLength),
    ),
) as { text: unknown; links: unknown; fields: unknown }
assert.ok(
    Array.isArray(content.text) &&
        Array.isArray(content.links) &&
        Array.isArray(content.fields),
)
call('release_content')
assert.equal(call('content_ptr'), 0)
call('close')
assert.equal(call('page_count'), 0)
