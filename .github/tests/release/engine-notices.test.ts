import { expect, test } from 'bun:test'
import {
    mkdirSync,
    mkdtempSync,
    rmSync,
    symlinkSync,
    writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
    browserBinary,
    browserTarget,
    invoiceBinary,
    invoiceTarget,
    imagesBinary,
    imagesTarget,
    layoutBinary,
    layoutTarget,
    securityBinary,
    securityTarget,
    viewerBinary,
    viewerTarget,
    wasmTarget,
    writeCargoInputs,
    writerBinary,
    writerTarget,
    type CargoEngineInputs,
} from '../../../scripts/engine-inputs.ts'
import { appendEngineNotices } from '../../scripts/release/engine-notices.ts'

function withBuild(
    run: (core: string, inputs: CargoEngineInputs, binary: string) => void,
): void {
    const root = mkdtempSync(join(tmpdir(), 'rentnerpdf-notices-'))
    try {
        const core = join(root, 'core')
        mkdirSync(join(core, 'assets/icc'), { recursive: true })
        writeFileSync(join(core, 'Cargo.lock'), 'lock')
        writeFileSync(join(core, 'assets/icc/LICENSE'), 'ICC text\r\n')
        const binary = join(core, 'mock.wasm')
        writeFileSync(binary, 'engine')
        const inputs: CargoEngineInputs = {
            target: wasmTarget,
            profile: 'wasm-release',
            crates: [['path:Cargo.toml', ['default']]],
        }
        writeCargoInputs(core, core, inputs, binary)
        run(core, inputs, binary)
    } finally {
        rmSync(root, { recursive: true, force: true })
    }
}

function notices(core: string, binary: string): string {
    return appendEngineNotices(
        'Manual notices',
        core,
        [{ target: wasmTarget, binary, inputsDirectory: core }],
        true,
    )
}

test('retains the manual notices, features and embedded ICC license', () => {
    withBuild((core, _, binary) => {
        const output = notices(core, binary)
        expect(output).toStartWith('Manual notices\n\n')
        expect(output).toContain(wasmTarget)
        expect(output).toContain('default')
        expect(output).toContain('### ICC profile license\n\n    ICC text\n')
        writeFileSync(join(core, 'assets/icc/LICENSE'), ' ')
        expect(() => notices(core, binary)).toThrow('Empty ICC license')
    })
})

test('rejects a license outside the package', () => {
    withBuild((core, _, binary) => {
        const external = join(core, '../external')
        mkdirSync(external)
        writeFileSync(join(external, 'LICENSE'), 'other text')
        const icc = join(core, 'assets/icc')
        rmSync(icc, { recursive: true })
        symlinkSync(external, icc, 'junction')
        expect(() => notices(core, binary)).toThrow(
            'outside the core directory',
        )
    })
})

test('rejects extra or substituted release inputs', () => {
    withBuild((core, inputs, binary) => {
        inputs.crates.push(['path:helper/Cargo.toml', []])
        writeCargoInputs(core, core, inputs, binary)
        expect(() => notices(core, binary)).toThrow(
            'Unexpected Cargo dependencies',
        )
        inputs.crates.shift()
        writeCargoInputs(core, core, inputs, binary)
        expect(() => notices(core, binary)).toThrow(
            'Unexpected Cargo dependencies',
        )
    })
})

test('checks separate Cargo receipts for PDF, layout, invoice and writer binaries', () => {
    withBuild((core, inputs, engine) => {
        const viewer = join(core, viewerBinary)
        writeFileSync(viewer, 'viewer')
        writeCargoInputs(core, core, inputs, viewer)
        expect(() => notices(core, viewer)).toThrow('WebAssembly features')
        writeCargoInputs(
            core,
            core,
            {
                ...inputs,
                crates: [['path:Cargo.toml', ['viewer']]],
            },
            viewer,
        )
        for (const [name, target] of [
            [layoutBinary, layoutTarget],
            [imagesBinary, imagesTarget],
            [securityBinary, securityTarget],
            [writerBinary, writerTarget],
        ] as const) {
            const module = join(core, name)
            writeFileSync(module, name)
            writeCargoInputs(
                core,
                core,
                { ...inputs, crates: [['path:Cargo.toml', ['viewer']]] },
                module,
            )
            expect(notices(core, module)).toContain(target)
        }
        // The engine for browsers comes without the dictionaries.
        const browser = join(core, browserBinary)
        writeFileSync(browser, 'browser')
        writeCargoInputs(
            core,
            core,
            { ...inputs, crates: [['path:Cargo.toml', ['live-preview']]] },
            browser,
        )
        expect(notices(core, browser)).toContain(browserTarget)
        // The invoice reader is built without default features and the viewer.
        const invoice = join(core, invoiceBinary)
        writeFileSync(invoice, 'invoice')
        writeCargoInputs(
            core,
            core,
            { ...inputs, crates: [['path:Cargo.toml', ['viewer']]] },
            invoice,
        )
        expect(() => notices(core, invoice)).toThrow('WebAssembly features')
        writeCargoInputs(
            core,
            core,
            { ...inputs, crates: [['path:Cargo.toml', []]] },
            invoice,
        )
        expect(notices(core, invoice)).toContain(invoiceTarget)
        expect(notices(core, engine)).toContain('default')
        expect(notices(core, viewer)).toContain(viewerTarget)
        writeFileSync(viewer, 'other')
        expect(() => notices(core, viewer)).toThrow('Cargo inputs do not match')
    })
})

test('checks the release profile, binary and lockfile against the receipt', () => {
    withBuild((core, inputs, binary) => {
        writeCargoInputs(core, core, { ...inputs, profile: 'dev' }, binary)
        expect(() => notices(core, binary)).toThrow('Cargo inputs do not match')
        writeCargoInputs(core, core, inputs, binary)
        writeFileSync(binary, 'other')
        expect(() => notices(core, binary)).toThrow('Cargo inputs do not match')
        writeCargoInputs(core, core, inputs, binary)
        writeFileSync(join(core, 'Cargo.lock'), 'other')
        expect(() => notices(core, binary)).toThrow('Cargo inputs do not match')
    })
})
