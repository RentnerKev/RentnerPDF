import { describe, expect, test } from 'bun:test'
import { parseIntellisenseArgs } from '../../../../scripts/tailwind/intellisense/args.ts'

const fixture = '/repo/tests/e2e/fixtures/tanstack-start/'

describe('intellisense:check arguments', () => {
    test('defaults to all scenarios and the fixture', () => {
        expect(parseIntellisenseArgs([], fixture)).toEqual({
            mode: 'all',
            keep: false,
            tanstackSource: fixture,
        })
        expect(parseIntellisenseArgs(['bun', '--keep'], fixture)).toEqual({
            mode: 'bun',
            keep: true,
            tanstackSource: fixture,
        })
    })

    test('never reads the --tanstack-source path as the mode', () => {
        expect(
            parseIntellisenseArgs(['--tanstack-source', '../my-app'], fixture),
        ).toEqual({ mode: 'all', keep: false, tanstackSource: '../my-app' })
        expect(
            parseIntellisenseArgs(
                ['--tanstack-source', '../my-app', 'tanstack'],
                fixture,
            ),
        ).toEqual({
            mode: 'tanstack',
            keep: false,
            tanstackSource: '../my-app',
        })
        expect(
            parseIntellisenseArgs(
                ['tanstack', '--tanstack-source', 'bun'],
                fixture,
            ),
        ).toEqual({ mode: 'tanstack', keep: false, tanstackSource: 'bun' })
    })

    test('rejects an unknown mode and a missing source path', () => {
        expect(() => parseIntellisenseArgs(['tanstak'], fixture)).toThrow(
            'Unknown mode tanstak',
        )
        expect(() =>
            parseIntellisenseArgs(['--tanstack-sourc', '../my-app'], fixture),
        ).toThrow('Unknown mode ../my-app')
        for (const args of [
            ['--tanstack-source'],
            ['--tanstack-source', '--keep'],
        ])
            expect(() => parseIntellisenseArgs(args, fixture)).toThrow(
                '--tanstack-source needs a path',
            )
    })
})
