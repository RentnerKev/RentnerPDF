// context7.json tells Context7 which files of this repository to index for
// coding agents and which rules to give them. Context7 rejects a file outside
// its schema limits, and a rule that names a removed export misleads every
// agent that reads it: this test checks the file against both.
import { describe, expect, test } from 'bun:test'
import { existsSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import context7 from '../../../../context7.json' with { type: 'json' }
import packageJson from '../../../../package.json' with { type: 'json' }

const root = fileURLToPath(new URL('../../../../', import.meta.url))

// The top-level fields of https://context7.com/schema/context7.json.
const schemaFields = new Set([
    '$schema',
    'projectTitle',
    'description',
    'branch',
    'folders',
    'excludeFolders',
    'excludeFiles',
    'includeExtensions',
    'rules',
    'disallow',
    'redirect',
    'previousVersions',
    'url',
    'public_key',
])

// React's own hooks, named in the rules next to the React entry.
const reactApi = new Set(['use'])

const specifier = /'@rentnerkev\/pdf(\/[\w-]+)?'/g
const call = /(?<![\w$.])([A-Za-z_$][\w$]*)\(/g
const element = /<([A-Z][\w$]*)/g
const guide = /\bdocs\/[\w/-]+\.md\b/g

/** The root entry and every subpath entry a rule names. */
const entriesOf = (rule: string): string[] => [
    '.',
    ...Array.from(rule.matchAll(specifier), (match) => `.${match[1] ?? ''}`),
]

/** The runtime exports of a public entry, read from its source module. */
async function exportsOf(entry: string): Promise<Set<string>> {
    const name = entry === '.' ? 'index' : entry.slice(2)
    const module: Record<string, unknown> = await import(`../../${name}.ts`)
    return new Set(Object.keys(module))
}

const entries = [...new Set(context7.rules.flatMap(entriesOf))]

describe('context7.json', () => {
    test('stays within the schema limits of Context7', () => {
        expect(
            Object.keys(context7).filter((field) => !schemaFields.has(field)),
        ).toEqual([])
        expect(context7.url).toBe('https://context7.com/rentnerkev/rentnerpdf')
        expect(context7.public_key).toMatch(/^pk_\w+$/)
        expect(context7.projectTitle.length).toBeWithin(1, 101)
        expect(context7.description.length).toBeWithin(10, 501)
        expect(context7.rules.length).toBeLessThanOrEqual(50)
        expect(new Set(context7.rules).size).toBe(context7.rules.length)
        expect(
            context7.rules.filter(
                (rule) => rule.length === 0 || rule.length > 255,
            ),
        ).toEqual([])
        expect(context7.excludeFolders.length).toBeLessThanOrEqual(50)
        expect(context7.excludeFiles.length).toBeLessThanOrEqual(100)
        expect(
            context7.excludeFiles.filter((file) => /[/\\]/.test(file)),
        ).toEqual([])
    })

    test('excludes folders that exist in the repository', () => {
        expect(
            context7.excludeFolders.filter((folder) => {
                const path = join(root, folder)
                return !existsSync(path) || !statSync(path).isDirectory()
            }),
        ).toEqual([])
    })

    test('names only public entries, their exports and existing guides', async () => {
        expect(
            entries.filter((entry) => !(entry in packageJson.exports)),
        ).toEqual([])
        const exported = new Map(
            await Promise.all(
                entries.map(
                    async (entry) => [entry, await exportsOf(entry)] as const,
                ),
            ),
        )
        const unknown: string[] = []
        for (const rule of context7.rules) {
            const available = new Set(reactApi)
            for (const entry of entriesOf(rule))
                for (const name of exported.get(entry) ?? [])
                    available.add(name)
            const names = [
                ...Array.from(rule.matchAll(call), (match) => match[1] ?? ''),
                ...Array.from(
                    rule.matchAll(element),
                    (match) => match[1] ?? '',
                ),
            ]
            for (const name of names)
                if (!available.has(name)) unknown.push(`${name}: ${rule}`)
            for (const [path] of rule.matchAll(guide))
                if (!existsSync(join(root, path)))
                    unknown.push(`${path}: ${rule}`)
        }
        expect(unknown).toEqual([])
    })
})
