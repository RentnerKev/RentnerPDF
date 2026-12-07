import { expect, test } from 'bun:test'
import { flagValue, flagValues } from '../../scripts/lib/args.ts'

test('flagValues reads every occurrence; a trailing flag has an empty value', () => {
    const browsers = ['--browser', 'chromium', '--browser', 'firefox']
    expect(flagValues(browsers, '--index')).toEqual([])
    expect(flagValues(browsers, '--browser')).toEqual(['chromium', 'firefox'])
    expect(flagValues(['--index'], '--index')).toEqual([''])
})

test('flagValue reads the first occurrence; a trailing flag has no value', () => {
    expect(flagValue(['--out', 'packages'], '--native')).toBeUndefined()
    expect(flagValue(['--out', 'a', '--out', 'b'], '--out')).toBe('a')
    expect(flagValue(['--out'], '--out')).toBeUndefined()
})
