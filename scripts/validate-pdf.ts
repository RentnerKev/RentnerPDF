// Validates RentnerPDF's standards output with the reference validators:
// renders every corpus document (fixtures/documents) with a standard and
// checks it with veraPDF; with `--zugferd` it also renders the ZUGFeRD
// recipe (docs/recipes/zugferd.md) and checks it with Mustang. CI runs it in
// the Standards workflow; locally it needs Java 17 or later.
//
//     bun scripts/validate-pdf.ts --install                  # download the validators once
//     bun scripts/validate-pdf.ts --flavour 3b --zugferd     # PDF/A-3b corpus and ZUGFeRD sample
//     bun scripts/validate-pdf.ts --flavour ua1              # PDF/UA-1 corpus
//
// `--flavour` takes veraPDF's flavour names; repeat it to check several.
// PDF/A and PDF/UA do not allow letterheads (embedded PDF pages), so they
// are left out of the corpus documents.
import { spawnSync } from 'node:child_process'
import {
    copyFileSync,
    mkdirSync,
    mkdtempSync,
    readFileSync,
    rmSync,
    writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { parseArgs } from 'node:util'
import {
    createEngine,
    type DocumentInput,
    type PageInput,
    type Standard,
} from '../web/src/index.ts'
import { corpusDocuments } from '../web/src/tests/corpus/documents.tsx'
import { corpusFonts, corpusTheme } from '../web/src/tests/corpus/theme.ts'
import { fixtureDocument } from '../web/src/tests/fixtures.ts'
import {
    defaultToolsDirectory,
    installTools,
    mustang,
    tools,
    verapdf,
    verifiedTool,
} from './standards/tools.ts'

/** veraPDF flavours and the standard the corpus is rendered with. */
const flavours: Readonly<Record<string, Standard>> = {
    '2b': 'pdf-a-2b',
    '2u': 'pdf-a-2u',
    '3b': 'pdf-a-3b',
    '3u': 'pdf-a-3u',
    ua1: 'pdf-ua-1',
}

/** The corpus documents carry no date; PDF/A needs one (PDF/UA keeps it). */
const creationDate = '2026-12-01T09:30:00+01:00'

const root = fileURLToPath(new URL('../', import.meta.url))

const { values } = parseArgs({
    options: {
        flavour: { type: 'string', multiple: true },
        zugferd: { type: 'boolean', default: false },
        out: { type: 'string' },
        tools: { type: 'string' },
        java: { type: 'string' },
        install: { type: 'boolean', default: false },
    },
    strict: true,
})

const toolsDirectory = resolve(values.tools ?? defaultToolsDirectory)
const selected = values.flavour ?? (values.install ? [] : ['3b'])
for (const flavour of selected) {
    if (flavours[flavour] === undefined) {
        throw new Error(
            `unknown flavour ${flavour}; known: ${Object.keys(flavours).join(', ')}`,
        )
    }
}

if (values.install) {
    await installTools(toolsDirectory)
    console.log(`Validators in ${toolsDirectory}`)
    if (selected.length === 0 && !values.zugferd) process.exit(0)
}

const java =
    values.java ??
    (process.env.JAVA_HOME
        ? join(process.env.JAVA_HOME, 'bin', 'java')
        : 'java')

/** Explains how to get what is missing and stops with exit code 2. */
const missing = (problem: string): never => {
    const list = tools
        .map(
            (tool) =>
                `  - ${tool.name} ${tool.version}: ${tool.url} (SHA-256 ${tool.sha256})`,
        )
        .join('\n')
    console.error(`${problem}

The standards check needs Java 17 or later and two validators:
${list}

Install a JDK or JRE (for example Eclipse Temurin 21) and run
    bun scripts/validate-pdf.ts --install
to download the validators into ${defaultToolsDirectory} (checksums are
verified), or pass --java <path> and --tools <directory>.`)
    process.exit(2)
}

const javaVersion = spawnSync(java, ['-version'], { encoding: 'utf8' })
if (javaVersion.error !== undefined || javaVersion.status !== 0) {
    missing(`Java was not found (${java}).`)
}
const verapdfJar =
    verifiedTool(verapdf, toolsDirectory) ??
    missing(`${verapdf.name} ${verapdf.version} is not in ${toolsDirectory}.`)
const mustangJar = values.zugferd
    ? (verifiedTool(mustang, toolsDirectory) ??
      missing(
          `${mustang.name} ${mustang.version} is not in ${toolsDirectory}.`,
      ))
    : undefined

const out = resolve(
    values.out ?? mkdtempSync(join(tmpdir(), 'rentnerpdf-standards-')),
)
mkdirSync(out, { recursive: true })

const withoutLetterheads = (page: PageInput): PageInput => {
    const result: PageInput = { ...page }
    delete result.letterhead
    for (const key of ['first', 'odd', 'even', 'last'] as const) {
        const variant = result[key]
        if (variant?.letterhead !== undefined) {
            const { letterhead: _, ...rest } = variant
            result[key] = rest
        }
    }
    return result
}

const withStandard = (
    document: DocumentInput,
    standard: Standard,
): DocumentInput => ({
    ...document,
    meta: {
        ...document.meta,
        creationDate: document.meta?.creationDate ?? creationDate,
    },
    pages: document.pages.map(withoutLetterheads),
    standards: [standard],
})

// The corpus engine: the S6 typography documents need the corpus fonts.
const engine = await createEngine({ fonts: corpusFonts, theme: corpusTheme })
let failed = false

for (const flavour of selected) {
    const standard = flavours[flavour] as Standard
    const directory = join(out, flavour)
    mkdirSync(directory, { recursive: true })
    // oxlint-disable-next-line no-await-in-loop -- one flavour after another; its documents render in parallel
    const files = await Promise.all(
        corpusDocuments.map(async ({ name }) => {
            const document = withStandard(
                fixtureDocument(name, 'documents'),
                standard,
            )
            const file = join(directory, `${name}.pdf`)
            writeFileSync(file, await engine.render(document))
            return file
        }),
    )
    console.log(
        `veraPDF ${verapdf.version}, flavour ${flavour}: ${files.length} corpus documents`,
    )
    const result = spawnSync(
        java,
        [
            '-jar',
            verapdfJar,
            '--flavour',
            flavour,
            '--format',
            'text',
            ...files,
        ],
        { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 },
    )
    process.stdout.write(result.stdout)
    process.stderr.write(result.stderr)
    const passed = result.stdout
        .split('\n')
        .filter((line) => line.startsWith('PASS ')).length
    if (result.status !== 0 || passed !== files.length) {
        failed = true
        console.error(
            `veraPDF: ${passed} of ${files.length} documents conform to ${standard}`,
        )
        // The failed rules, for the CI log.
        const details = spawnSync(
            java,
            [
                '-jar',
                verapdfJar,
                '--flavour',
                flavour,
                '--format',
                'text',
                '-v',
                ...files,
            ],
            { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 },
        )
        process.stdout.write(details.stdout)
    }
}

if (mustangJar !== undefined) {
    // Runs the recipe as the docs show it, in a directory with its XML.
    const workspace = mkdtempSync(join(tmpdir(), 'rentnerpdf-zugferd-'))
    copyFileSync(
        resolve(root, 'fixtures/zugferd/factur-x.xml'),
        join(workspace, 'factur-x.xml'),
    )
    const cwd = process.cwd()
    process.chdir(workspace)
    try {
        await import(
            new URL(
                '../web/src/tests/docs/recipes/zugferd.tsx',
                import.meta.url,
            ).href
        )
    } finally {
        process.chdir(cwd)
    }
    const file = join(out, 'zugferd-invoice.pdf')
    writeFileSync(file, readFileSync(join(workspace, 'RE-2026-0042.pdf')))
    rmSync(workspace, { recursive: true, force: true })
    console.log(`Mustang ${mustang.version}: ${file}`)
    const result = spawnSync(
        java,
        [
            '-jar',
            mustangJar,
            '--no-notices',
            '--action',
            'validate',
            '--source',
            file,
        ],
        { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 },
    )
    process.stdout.write(result.stdout)
    process.stderr.write(result.stderr)
    // The PDF part, the XML part and the whole file each have a summary.
    const statuses = [...result.stdout.matchAll(/<summary status="(\w+)"/g)]
    const valid =
        statuses.length > 0 && statuses.every((status) => status[1] === 'valid')
    if (result.status !== 0 || !valid) {
        failed = true
        console.error('Mustang: the ZUGFeRD sample is not valid')
    }
}

console.log(`PDFs in ${out}`)
if (failed) process.exit(1)
console.log('All documents are valid.')
