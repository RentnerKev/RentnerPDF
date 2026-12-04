import { describe, expect, test } from 'bun:test'
import { fileURLToPath } from 'node:url'
import {
    clientEngineMessage,
    displayId,
    packageModulePath,
} from '../../vite/client-bundle.ts'

describe('package modules', () => {
    test('are found in installed copies of every package manager layout', () => {
        for (const id of [
            '/app/node_modules/@rentnerkev/pdf/dist/engine/backend.js',
            '/app/node_modules/.bun/@rentnerkev+pdf@1.1.0/node_modules/@rentnerkev/pdf/dist/engine/backend.js',
            '/app/node_modules/.pnpm/@rentnerkev+pdf@1.1.0/node_modules/@rentnerkev/pdf/dist/engine/backend.js',
            'C:\\app\\node_modules\\@rentnerkev\\pdf\\dist\\engine\\backend.js',
            '/app/node_modules/@rentnerkev/pdf/dist/engine/backend.js?v=1a2b',
        ])
            expect(packageModulePath(id)).toBe('engine/backend')
    })

    test('are found in a linked checkout next to the plugin', () => {
        const source = fileURLToPath(new URL('../../', import.meta.url))
        expect(packageModulePath(`${source}wasm/loader.ts`)).toBe('wasm/loader')
        expect(
            packageModulePath('/repo/dist/native/loader.js', '/repo/dist/'),
        ).toBe('native/loader')
    })

    test('exclude the app and other packages', () => {
        for (const id of [
            '/app/src/engine/backend.ts',
            '/app/node_modules/@rentnerkev/pdf-extra/dist/engine/backend.js',
            '/app/node_modules/@rentnerkev/toasts/dist/index.js',
            '\0vite/preload-helper.js',
        ])
            expect(packageModulePath(id)).toBeUndefined()
    })
})

describe('error message', () => {
    test('names modules relative to the project root, without queries', () => {
        expect(
            displayId('/app/src/routes/admin.tsx?tsr-split=component', '/app'),
        ).toBe('src/routes/admin.tsx')
        expect(displayId('C:\\app\\src\\routes\\admin.tsx', 'C:\\app')).toBe(
            'src/routes/admin.tsx',
        )
        expect(displayId('/elsewhere/admin.tsx', '/app')).toBe(
            '/elsewhere/admin.tsx',
        )
        expect(displayId('/app/src/admin.tsx', undefined)).toBe(
            '/app/src/admin.tsx',
        )
    })

    test('reads well for one, several or no importers', () => {
        expect(clientEngineMessage(['src/a.tsx'])).toStartWith(
            'src/a.tsx imports the RentnerPDF engine',
        )
        expect(clientEngineMessage(['src/a.tsx', 'src/b.tsx'])).toStartWith(
            'src/a.tsx, src/b.tsx import the RentnerPDF engine',
        )
        expect(clientEngineMessage([])).toStartWith(
            'A module imports the RentnerPDF engine',
        )
    })
})
