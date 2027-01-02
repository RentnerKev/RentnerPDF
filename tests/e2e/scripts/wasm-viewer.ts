import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const [engine, browser, viewer, layout, images, security, writer] = process.argv
    .slice(2)
    .map((path) => new WebAssembly.Module(readFileSync(path)))
assert.ok(
    engine && browser && viewer && layout && images && security && writer,
    'Pass both engines and the PDF, layout, image, security and writer WASM files',
)

// Each binary must export just its own entry points.
function entries(module: WebAssembly.Module): string[] {
    return WebAssembly.Module.exports(module)
        .map(({ name }) => name)
        .filter((name) => name.startsWith('rpdf_'))
        .toSorted()
}
function own(prefix: string, ...names: string[]): string[] {
    return names.map((name) => prefix + name).toSorted()
}
/** What the reader, the layout and the writer of the viewer share. */
const shared = [
    'abi_version',
    'close',
    'content_len',
    'content_ptr',
    'input',
    'release_content',
]
const pages = [
    ...shared,
    'frame_height',
    'frame_ptr',
    'frame_width',
    'initial_view',
    'outline',
    'page_content',
    'page_count',
    'page_height',
    'page_width',
    'release_frame',
    'render',
    'take_missing',
]
assert.ok(entries(engine).includes('rpdf_abi_version'))
assert.ok(!entries(engine).some((name) => name.startsWith('rpdf_viewer_')))
// The engine for browsers asks for its dictionaries.
assert.deepEqual(
    entries(browser),
    [...entries(engine), 'rpdf_take_missing_dictionaries'].toSorted(),
)
assert.deepEqual(
    entries(viewer),
    own(
        'rpdf_viewer_',
        ...pages,
        'image',
        'invoice',
        'is_encrypted',
        'missing_fonts',
        'open',
        'open_decrypted',
        'render_transparent',
        'standard_font',
    ),
)
assert.deepEqual(
    entries(layout),
    own(
        'rpdf_viewer_',
        ...pages,
        'add_asset',
        'add_dictionary',
        'add_font',
        'add_font_fallback',
        'take_missing_dictionaries',
        'open_layout',
        'shape',
        'unpack_font',
    ),
)
assert.deepEqual(
    entries(writer),
    own(
        'rpdf_viewer_',
        ...shared,
        'annotations',
        'fill',
        'form_font',
        'form_text',
        'image',
        'open',
    ),
)
assert.deepEqual(
    entries(images),
    own('rpdf_images_', 'abi_version', 'decode', 'input', 'output', 'release'),
)
assert.deepEqual(
    entries(security),
    own(
        'rpdf_security_',
        'abi_version',
        'decrypt',
        'input',
        'output',
        'output_len',
    ),
)
// The reader and the writer have JPEG 2000 and JBIG2 images decoded by the
// image module, which their host connects.
function imports(module: WebAssembly.Module): string[] {
    return WebAssembly.Module.imports(module).map(
        ({ module: from, name, kind }) => `${kind} ${from}.${name}`,
    )
}
for (const module of [layout, images, security])
    assert.deepEqual(imports(module), [])
for (const module of [viewer, writer])
    assert.deepEqual(imports(module), ['function images.decode'])
let decodes = 0
const host = { images: { decode: () => (decodes++, 0) } }

for (const [module, name, expected] of [
    [layout, 'rpdf_viewer_abi_version', 10],
    [writer, 'rpdf_viewer_abi_version', 10],
    [images, 'rpdf_images_abi_version', 1],
    [security, 'rpdf_security_abi_version', 1],
] as const) {
    const instance = new WebAssembly.Instance(module, host)
    assert.equal((instance.exports[name] as () => number)(), expected)
}
const { exports } = new WebAssembly.Instance(viewer, host)
function call(name: string, ...args: number[]): number {
    const operation = exports[`rpdf_viewer_${name}`]
    assert.equal(typeof operation, 'function')
    return (operation as (...args: number[]) => number)(...args)
}

assert.equal(call('abi_version'), 10)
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
const font = readFileSync('web/src/fonts/FoxitSans.pfb')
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
// The letterhead has no image that another module decodes.
assert.equal(decodes, 0)
