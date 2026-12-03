import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { rentnerPdf } from '../../vite.ts'
import { NITRO_TRACE_DEPS } from '../../vite/plugin.ts'
import type { NitroOptionsLike } from '../../vite/Types/plugin.ts'

// A throwaway project with React installed and one without it.
let withReact: string
let withoutReact: string

beforeAll(() => {
    withReact = mkdtempSync(join(tmpdir(), 'rentnerpdf-vite-react-'))
    withoutReact = mkdtempSync(join(tmpdir(), 'rentnerpdf-vite-plain-'))
    for (const project of [withReact, withoutReact])
        writeFileSync(join(project, 'package.json'), '{"type":"module"}')
    for (const name of ['react', 'react-dom']) {
        const directory = join(withReact, 'node_modules', name)
        mkdirSync(directory, { recursive: true })
        writeFileSync(
            join(directory, 'package.json'),
            JSON.stringify({ name, version: '19.3.1', main: 'index.js' }),
        )
    }
})

afterAll(() => {
    for (const project of [withReact, withoutReact])
        rmSync(project, { recursive: true, force: true })
})

const setup = (options: NitroOptionsLike): NitroOptionsLike => {
    rentnerPdf().nitro.setup({ options })
    return options
}

describe('Nitro module', () => {
    test('keeps RentnerPDF and React external in the server output', () => {
        expect(setup({ rootDir: withReact }).traceDeps).toEqual([
            ...NITRO_TRACE_DEPS,
        ])
    })

    test('keeps the app traceDeps and adds each package once', () => {
        const pattern = /^@app\//
        const options = setup({
            rootDir: withReact,
            traceDeps: ['sharp', pattern, 'react'],
        })
        expect(options.traceDeps).toEqual([
            'sharp',
            pattern,
            'react',
            '@rentnerkev/pdf',
            'react-dom',
        ])
        rentnerPdf().nitro.setup({ options })
        expect(options.traceDeps).toHaveLength(5)
    })

    test('leaves React alone in projects without it', () => {
        expect(setup({ rootDir: withoutReact }).traceDeps).toEqual([
            '@rentnerkev/pdf',
        ])
    })
})

/** Runs the plugin's resolveId as Vite would; returns the build error. */
const resolve = (
    command: 'build' | 'serve',
    consumer: 'client' | 'server' | undefined,
    source: string,
    ssr?: boolean,
    client?: 'error' | 'allow',
): string | null => {
    const plugin = rentnerPdf(client === undefined ? {} : { client })
    plugin.configResolved({ command })
    try {
        plugin.resolveId.call(
            {
                ...(consumer === undefined
                    ? {}
                    : { environment: { config: { consumer } } }),
                error(message: string): never {
                    throw new Error(message)
                },
            },
            source,
            '/app/src/routes/invoice.tsx',
            ssr === undefined ? undefined : { ssr },
        )
        return null
    } catch (error) {
        return (error as Error).message
    }
}

describe('client guard', () => {
    test('fails client builds that import the engine', () => {
        for (const source of ['@rentnerkev/pdf', '@rentnerkev/pdf/react']) {
            expect(resolve('build', 'client', source)).toBe(
                `/app/src/routes/invoice.tsx imports ${source} into a client bundle. RentnerPDF renders on the server: import it from server functions, server routes or other server-only modules. Type-only imports (\`import type\`) are fine; to render on WebAssembly in the browser on purpose, use rentnerPdf({ client: 'allow' }).`,
            )
        }
        expect(resolve('build', 'client', '@rentnerkev/pdf/node')).toBe(
            `/app/src/routes/invoice.tsx imports @rentnerkev/pdf/node into a client bundle. RentnerPDF renders on the server: import it from server functions, server routes or other server-only modules. Type-only imports (\`import type\`) are fine.`,
        )
    })

    test("client: 'allow' lets the engine into client builds", () => {
        for (const source of ['@rentnerkev/pdf', '@rentnerkev/pdf/react'])
            expect(
                resolve('build', 'client', source, undefined, 'allow'),
            ).toBeNull()
        expect(
            resolve(
                'build',
                'client',
                '@rentnerkev/pdf/node',
                undefined,
                'allow',
            ),
        ).toContain('into a client bundle')
    })

    test('the AI entry is available to server builds only', () => {
        const source = '@rentnerkev/pdf/ai'
        const message = resolve('build', 'client', source)
        expect(message).toContain(`imports ${source} into a client bundle`)
        expect(message).not.toContain("client: 'allow'")
        expect(resolve('build', 'client', source, undefined, 'allow')).toBe(
            message,
        )
        expect(resolve('build', 'server', source)).toBeNull()
    })

    test('allows server builds, the dev server and browser-safe entries', () => {
        expect(resolve('build', 'server', '@rentnerkev/pdf/react')).toBeNull()
        expect(resolve('serve', 'client', '@rentnerkev/pdf/react')).toBeNull()
        for (const source of [
            '@rentnerkev/pdf/tailwind-merge',
            '@rentnerkev/pdf/tailwind.css',
            '@rentnerkev/pdf/jsx-runtime',
            'react',
        ])
            expect(resolve('build', 'client', source)).toBeNull()
    })

    test('falls back to the ssr flag before the environment API', () => {
        expect(resolve('build', undefined, '@rentnerkev/pdf', true)).toBeNull()
        expect(resolve('build', undefined, '@rentnerkev/pdf')).toContain(
            'into a client bundle',
        )
    })
})
