// The engine for browsers, which gets its dictionaries for line breaks from
// the host, against the full engine, which has them.
import { beforeAll, describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { createEngine, type DocumentInput } from '../../index.ts'
import { createWasmBackend } from '../../engine/backends/wasm.ts'
import { encodeDocument } from '../../engine/encode.ts'
import type { Backend } from '../../engine/Types/backend.types.ts'
import type { Limits } from '../../engine/Types/limits.types.ts'
import { dictionaryFiles, withDictionaries } from '../../wasm/dictionaries.ts'
import type { WasmBinding } from '../../wasm/Types/binding.types.ts'
import { fixture, notoSans } from '../fixtures.ts'
import { same } from '../same-bytes.ts'
import { settle } from '../settle.ts'

function packaged(name: string): Uint8Array<ArrayBuffer> {
    return new Uint8Array(
        readFileSync(new URL(`../../wasm/pkg/${name}`, import.meta.url)),
    )
}

const thai = fixture('fonts/NotoSansThai-Regular.ttf')
const texts = {
    thai: 'ภาษาไทยเป็นภาษาที่มีระดับเสียงของคำแน่นอนและไม่มีการเว้นวรรคระหว่างคำในประโยค',
    lao: 'ພາສາລາວແມ່ນພາສາທາງການຂອງປະເທດລາວແລະເປັນພາສາທີ່ໃຊ້ທົ່ວໄປ',
    khmer: 'ភាសាខ្មែរគឺជាភាសាផ្លូវការរបស់ប្រទេសកម្ពុជានិងជាភាសាដែលប្រើទូទៅ',
    myanmar: 'မြန်မာဘာသာစကားသည်မြန်မာနိုင်ငံ၏ရုံးသုံးဘာသာစကားဖြစ်သည်',
} as const

function documentOf(...lines: readonly string[]): DocumentInput {
    return {
        v: 1,
        meta: { creationDate: '2026-01-02T03:04:05Z' },
        pages: [
            {
                size: { width: 200, height: 300 },
                children: lines.map((text) => ({ t: 'text', text })),
            },
        ],
    }
}

let binding: WasmBinding
/** The slots that the engine asked for since the last check. */
let supplied: number[] = []
let broken: Uint8Array | undefined

beforeAll(async () => {
    // A module of its own, apart from the engines of the other tests: the
    // same URL would be the same module.
    const glue = Buffer.concat([
        Buffer.from('// The engine for browsers.\n'),
        packaged('rentnerpdf_wasm.js'),
    ]).toString('base64')
    binding = (await import(
        `data:text/javascript;base64,${glue}`
    )) as WasmBinding
    await binding.default({
        module_or_path: packaged('rentnerpdf_browser.wasm'),
    })
})

function backend(limits?: Limits): Backend {
    return createWasmBackend(
        binding,
        {
            fonts: [notoSans, thai],
            defaultFonts: [],
            strict: false,
            limits,
            imageCacheBytes: undefined,
            theme: {
                stylesheets: [],
                variables: [],
                rootFontSize: undefined,
            },
        },
        (run) =>
            withDictionaries(run, {
                takeMissing: binding.takeMissingDictionaries,
                supply: async (slot) => {
                    supplied.push(slot)
                    binding.supplyDictionary(
                        slot,
                        broken ?? packaged(dictionaryFiles[slot]!),
                    )
                },
            }),
    )
}

async function rendered(engine: Backend, ...lines: readonly string[]) {
    supplied = []
    return engine.render(encodeDocument(documentOf(...lines)))
}

describe('the engine for browsers', () => {
    test('names the dictionary that a text needs', async () => {
        const engine = backend()
        for (const [slot, text] of Object.values(texts).entries()) {
            expect(() =>
                engine.renderSync?.(encodeDocument(documentOf('Text', text))),
            ).toThrow('dictionary')
            expect(binding.takeMissingDictionaries()).toBe(1 << slot)
            expect(binding.takeMissingDictionaries()).toBe(0)
        }
        engine.renderSync?.(encodeDocument(documentOf('Text', '漢字', 'שלום')))
        expect(binding.takeMissingDictionaries()).toBe(0)
    })

    test('reports a file that is no dictionary', async () => {
        const engine = backend()
        broken = new TextEncoder().encode('<!doctype html>')
        try {
            const error = await settle(rendered(engine, texts.thai))
            expect(error).toBeInstanceOf(Error)
            expect(String(error)).toContain('the file holds no dictionary')
        } finally {
            broken = undefined
        }
    })

    test('asks for no dictionary after a document that never started', async () => {
        const engine = backend({ maxInputBytes: 1024 })
        broken = new Uint8Array()
        try {
            await settle(rendered(engine, texts.thai))
            expect(supplied).toEqual([0])
            const error = await settle(rendered(engine, 'Text'.repeat(1024)))
            expect(String(error)).toContain('LIMIT_EXCEEDED')
            expect(supplied).toEqual([])
        } finally {
            broken = undefined
        }
    })

    test('loads each dictionary once and breaks lines as the full engine', async () => {
        const full = await createEngine({
            backend: 'wasm',
            defaultFont: false,
            fonts: [notoSans, thai],
        })
        try {
            const engine = backend()
            for (const [lines, slots] of [
                [['Text'], []],
                [[texts.thai], [0]],
                [[texts.thai], []],
                [
                    ['Text', texts.myanmar, texts.lao],
                    [1, 3],
                ],
                [Object.values(texts), [2]],
            ] as const) {
                // eslint-disable-next-line no-await-in-loop -- each render has the dictionaries of the earlier ones
                const pdf = await rendered(engine, ...lines)
                expect(supplied).toEqual([...slots])
                expect(same(pdf, full.renderSync(documentOf(...lines)))).toBe(
                    true,
                )
            }
        } finally {
            await full.close()
        }
    })
})

describe('withDictionaries', () => {
    test('runs again until nothing is missing', async () => {
        const log: string[] = []
        const rounds = [0b1001, 0b0010, 0]
        let missing = 0
        const result = await withDictionaries(
            () => {
                missing = rounds.shift() ?? 0
                log.push('run')
                // A text inside of an image can leave its error out.
                if (missing === 0b1001) throw new Error('missing')
                return missing
            },
            {
                takeMissing: () => missing,
                supply: async (slot) => void log.push(`supply ${slot}`),
            },
        )
        expect(result).toBe(0)
        expect(log).toEqual([
            'run',
            'supply 0',
            'supply 3',
            'run',
            'supply 1',
            'run',
        ])
    })

    test('passes on the error of the run or of a dictionary', async () => {
        const failure = new Error('failed')
        function supply(): Promise<void> {
            return Promise.reject(failure)
        }
        expect(
            await settle(
                withDictionaries(
                    () => {
                        throw failure
                    },
                    { takeMissing: () => 0, supply },
                ),
            ),
        ).toBe(failure)
        expect(
            await settle(
                withDictionaries(() => 1, { takeMissing: () => 4, supply }),
            ),
        ).toBe(failure)
    })
})
