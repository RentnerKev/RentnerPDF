// Warnings in the console: once per engine, and only if `NODE_ENV` is
// `development`. Child processes, because Bun reads `NODE_ENV` at the start.
// Their JSX runtime records the source.
import { describe, expect, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'

const child = fileURLToPath(
    new URL('./console-warnings.child.tsx', import.meta.url),
)

const tsconfig = fileURLToPath(
    new URL('../../../../tsconfig.type-tests.json', import.meta.url),
)

/** The lines in the console after a render with `mode`. */
function logged(mode: string, nodeEnv: string | undefined): string[] {
    const { NODE_ENV: _, ...inherited } = process.env
    const { status, stderr } = spawnSync(
        process.execPath,
        [`--tsconfig-override=${tsconfig}`, child, mode],
        {
            encoding: 'utf8',
            env:
                nodeEnv === undefined
                    ? inherited
                    : { ...inherited, NODE_ENV: nodeEnv },
            timeout: 20_000,
        },
    )
    expect(status, stderr).toBe(0)
    return stderr.split(/\r?\n/).filter((line) => line !== '')
}

const at = String.raw`pages\[0\]\.children\[0\], .*console-warnings\.child\.tsx:\d+:\d+`
const property = expect.stringMatching(
    new RegExp(
        String.raw`^RentnerPDF UNKNOWN_PROPERTY: <Text> ignores \`language\`, which is none of its properties; did you mean \`lang\`\? \(at ${at}\)$`,
    ),
)
const unknownClass = expect.stringMatching(
    new RegExp(
        String.raw`^RentnerPDF UNKNOWN_CLASS: \`pading-4\`: .*; did you mean \`p-4\`\? \(at ${at}\)$`,
    ),
)

describe('warnings in the console', () => {
    test('appear once per engine during development', () => {
        expect(logged('plain', 'development')).toEqual([property, unknownClass])
        expect(logged('engines', 'development')).toEqual([
            property,
            unknownClass,
            property,
            unknownClass,
        ])
    }, 60_000)

    test('come from the React path as well', () => {
        expect(logged('react', 'development')).toEqual([
            property,
            unknownClass,
            expect.stringMatching(
                /`text-larg`.*\(at pages\[0\]\.children\[0\]\)$/,
            ),
        ])
    }, 30_000)

    test('do not repeat what a method returns or a callback receives', () => {
        expect(logged('returned', 'development')).toEqual([])
        expect(logged('silenced', 'development')).toEqual([])
    }, 60_000)

    test.each([undefined, 'production', 'test'])(
        'do not appear with NODE_ENV=%s',
        (nodeEnv) => {
            expect(logged('engines', nodeEnv)).toEqual([])
        },
        30_000,
    )
})
