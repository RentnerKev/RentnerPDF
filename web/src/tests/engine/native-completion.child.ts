import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { parentPort, Worker, workerData } from 'node:worker_threads'
import { linuxUsesMusl } from '../../native/linux-libc.ts'
import { nativeBinding, nativeTargetName } from '../../native/loader.ts'
import type { NativeBinding } from '../../native/Types/loader.types.ts'

const mode = workerData ?? process.argv[2]
const font = readFileSync(
    new URL('../../fonts/NotoSans-Regular.ttf', import.meta.url),
)
const document = Buffer.from('{"v":1,"pages":[{"children":[]}]}')

async function renderToExit(engine: ReturnType<typeof create>) {
    const pdf = await engine.render(document)
    if (pdf.toString('ascii', 0, 5) === '%PDF-') {
        process.exitCode = 0
        console.log('rendered')
    }
}

function create() {
    const binding = nativeBinding()
    return new binding.NativeEngine([font], [], { threads: 2 })
}

function views() {
    const engine = create()
    try {
        const pdf = engine.renderSync(document)
        const backing = new ArrayBuffer(document.length + 4, {
            maxByteLength: document.length + 8,
        })
        const input = new Uint8Array(backing, 4, document.length)
        backing.resize(0)
        const assets = [new Uint8Array(0)]
        Object.defineProperty(assets, 0, {
            get() {
                assert.deepEqual(engine.renderSync(document), pdf)
                backing.resize(document.length + 4)
                input.set(document)
                return new Uint8Array(0)
            },
        })
        assert.deepEqual(engine.renderSync(input, assets), pdf)

        const sparse: Uint8Array[] = []
        Object.defineProperty(sparse, 1, {
            // eslint-disable-next-line getter-return -- assert.fail() throws
            get() {
                assert.fail(
                    'an invalid asset must stop subsequent getter calls',
                )
            },
        })
        assert.throws(() => engine.renderSync(document, sparse), {
            code: 'InvalidArg',
        })

        const image = readFileSync(
            new URL('../../../../fixtures/images/rgb.png', import.meta.url),
        )
        const markup = Buffer.from(
            '<rpdf-document><rpdf-page><rpdf-image asset="0"></rpdf-image></rpdf-page></rpdf-document>',
        )
        const empty = new Uint8Array(0)
        const imageBacking = new ArrayBuffer(image.length + 4, {
            maxByteLength: image.length + 8,
        })
        const imageView = new Uint8Array(imageBacking, 4, image.length)
        const expected = engine.renderMarkupSync(markup, [image, empty], {
            values: 1,
        })
        imageBacking.resize(0)
        assert.deepEqual(
            engine.renderMarkupSync(markup, [imageView, empty], {
                get values() {
                    imageBacking.resize(image.length + 4)
                    imageView.set(image)
                    return 1
                },
            }),
            expected,
        )

        const plain = new Uint8Array(document)
        const shared = new Uint8Array(new SharedArrayBuffer(1))
        const constructor = Uint8Array
        let copied = false
        globalThis.Uint8Array = new Proxy(constructor, {
            construct(target, args, newTarget) {
                if (args[0] === shared) {
                    copied = true
                    structuredClone(plain.buffer, { transfer: [plain.buffer] })
                }
                return Reflect.construct(target, args, newTarget)
            },
        })
        try {
            assert.throws(
                () => engine.renderSync(plain, [shared]),
                /INVALID_DOCUMENT/,
            )
            assert.ok(copied)
        } finally {
            globalThis.Uint8Array = constructor
        }
    } finally {
        engine.close()
    }
}

async function transfer() {
    const engine = create()
    try {
        const sync = engine.renderSync(document)
        const detailed = (await engine.renderDetailed(document)).pdf
        for (const pdf of [sync, detailed]) {
            assert.ok(Buffer.isBuffer(pdf))
            const copy = Buffer.from(pdf)
            const backing = pdf.buffer
            assert.ok(backing instanceof ArrayBuffer)
            const view = new Uint8Array(backing, pdf.byteOffset, pdf.length)
            const transferred = structuredClone(view, { transfer: [backing] })
            assert.equal(pdf.length, 0)
            assert.deepEqual(Buffer.from(transferred), copy)
        }
    } finally {
        engine.close()
    }
}

/** Loads the addon again, which gives it a second environment. */
function secondBinding(): NativeBinding {
    const { arch, env, platform } = process
    const target = nativeTargetName(
        platform,
        arch,
        platform === 'linux' && linuxUsesMusl(),
    )
    const local = new URL(
        `../../native/rentnerpdf.${target}.node`,
        import.meta.url,
    )
    const loaded = { exports: {} as NativeBinding }
    process.dlopen(
        loaded,
        env.RENTNERPDF_NATIVE_LIBRARY_PATH ?? fileURLToPath(local),
    )
    return loaded.exports
}

async function environments() {
    const engine = create()
    const { NativeEngine } = secondBinding()
    assert.notEqual(NativeEngine, nativeBinding().NativeEngine)
    // Node.js refuses the receiver itself, Bun leaves that to the addon.
    assert.throws(
        () => NativeEngine.prototype.render.call(engine, document),
        'Bun' in globalThis
            ? { code: 'InvalidArg', message: /another environment/ }
            : { name: 'TypeError' },
    )
    const pdf = await engine.render(document)
    assert.equal(pdf.toString('ascii', 0, 5), '%PDF-')
    engine.close()
}

async function setters() {
    const engine = create()
    const invalid = Buffer.from('{}')
    const failures: unknown[] = []
    const uncaught: unknown[] = []
    process.on('uncaughtException', (error) => uncaught.push(error))
    // eslint-disable-next-line no-extend-native -- the hostile case under test
    Object.defineProperty(Object.prototype, 'code', {
        configurable: true,
        set() {
            throw new Error('a setter of Object.prototype ran')
        },
    })
    try {
        try {
            engine.renderSync(invalid)
        } catch (error) {
            failures.push(error)
        }
        await engine.render(invalid).catch((error: unknown) => {
            failures.push(error)
        })
    } finally {
        Reflect.deleteProperty(Object.prototype, 'code')
    }
    await new Promise((resolve) => setImmediate(resolve))
    assert.deepEqual(uncaught, [])
    assert.equal(failures.length, 2)
    for (const failure of failures) {
        assert.ok(failure instanceof Error)
        assert.match(failure.message, /INVALID_DOCUMENT/)
        assert.deepEqual(Object.getOwnPropertyDescriptor(failure, 'code'), {
            value: 'GenericFailure',
            writable: true,
            enumerable: true,
            configurable: true,
        })
    }
    engine.close()
}

if (mode === 'terminate') {
    const worker = new Worker(new URL(import.meta.url), { workerData: 'busy' })
    worker.once('message', async () => {
        await worker.terminate()
        console.log('terminated')
    })
} else if (mode === 'busy') {
    const engine = create()
    const pages = Array.from({ length: 60 }, () => ({
        children: [{ t: 'text', text: 'worker' }],
    }))
    const input = Buffer.from(JSON.stringify({ v: 1, pages }))
    void Promise.all(Array.from({ length: 12 }, () => engine.render(input)))
    parentPort?.postMessage('submitted', [])
} else if (mode === 'views') {
    views()
    console.log('views')
} else if (mode === 'transfer') {
    await transfer()
    console.log('transferred')
} else if (mode === 'environments') {
    await environments()
    console.log('separated')
} else if (mode === 'setters') {
    await setters()
    console.log('unaffected')
} else {
    const engine = create()
    if (mode === 'idle') {
        console.log('idle')
    } else {
        // A pending Promise alone cannot keep a Node event loop alive. No
        // timer, worker port or explicit close should be needed here.
        process.exitCode = 2
        void renderToExit(engine)
    }
}
