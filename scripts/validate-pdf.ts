// Validates RentnerPDF's standards output with the reference validators:
// renders every corpus document (fixtures/documents) and a letterhead sample
// with a standard and checks them with veraPDF; with `--zugferd` it also
// renders the ZUGFeRD recipe (docs/recipes/zugferd.md) and checks it with
// Mustang. CI runs it in the Standards workflow; locally it needs Java 17 or
// later.
//
//     bun scripts/validate-pdf.ts --install                  # download the validators once
//     bun scripts/validate-pdf.ts --flavour 3b --zugferd     # PDF/A-3b corpus and ZUGFeRD sample
//     bun scripts/validate-pdf.ts --flavour ua1              # PDF/UA-1 corpus
//     bun scripts/validate-pdf.ts --all --zugferd            # every supported flavour
//
// `--flavour` takes veraPDF's flavour names; repeat it to check several.
// Documents with a standard draw letterheads again, so the corpus keeps
// them; the letterhead sample (fixtures/pdf/letterhead-features.pdf) adds
// the drawing features of stationery from other programs and custom XMP
// metadata. Some documents use what PDF/A-1 forbids: the engine must refuse
// exactly those (`refusals`) with STANDARD_VIOLATION.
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
    RentnerPdfError,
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

/** veraPDF flavours and the standard the corpus is rendered with, in order. */
const flavours: ReadonlyMap<string, Standard> = new Map([
    ['1a', 'pdf-a-1a'],
    ['1b', 'pdf-a-1b'],
    ['2a', 'pdf-a-2a'],
    ['2b', 'pdf-a-2b'],
    ['2u', 'pdf-a-2u'],
    ['3a', 'pdf-a-3a'],
    ['3b', 'pdf-a-3b'],
    ['3u', 'pdf-a-3u'],
    ['4', 'pdf-a-4'],
    ['4f', 'pdf-a-4f'],
    ['4e', 'pdf-a-4e'],
    ['ua1', 'pdf-ua-1'],
])

/**
 * The documents the engine refuses with STANDARD_VIOLATION under a flavour,
 * and why. A refusal of any other document fails the check, and so does a
 * listed document that renders, so the list stays current.
 */
const transparency = 'PDF/A-1 forbids transparency'
const pdfA1Refusals: Readonly<Record<string, string>> = {
    'flex-grid': transparency,
    graphics: transparency,
    themes: transparency,
    's6-fonts': transparency,
    letterhead: transparency,
}
const refusals: Readonly<Record<string, Readonly<Record<string, string>>>> = {
    '1a': {
        ...pdfA1Refusals,
        'data-table':
            'its structure tree needs an array longer than PDF/A-1 allows',
    },
    '1b': pdfA1Refusals,
}

/** The corpus documents carry no date; PDF/A needs one (PDF/UA keeps it). */
const creationDate = '2026-12-01T09:30:00+01:00'

const root = fileURLToPath(new URL('../', import.meta.url))

const { values } = parseArgs({
    options: {
        flavour: { type: 'string', multiple: true },
        all: { type: 'boolean', default: false },
        zugferd: { type: 'boolean', default: false },
        out: { type: 'string' },
        tools: { type: 'string' },
        java: { type: 'string' },
        install: { type: 'boolean', default: false },
    },
    strict: true,
})

const toolsDirectory = resolve(values.tools ?? defaultToolsDirectory)
const selected = values.all
    ? [...flavours.keys()]
    : (values.flavour ?? (values.install ? [] : ['3b']))
for (const flavour of selected) {
    if (!flavours.has(flavour)) {
        throw new Error(
            `unknown flavour ${flavour}; known: ${[...flavours.keys()].join(', ')}`,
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

const withStandard = (
    document: DocumentInput,
    standard: Standard,
): DocumentInput => ({
    ...document,
    meta: {
        ...document.meta,
        creationDate: document.meta?.creationDate ?? creationDate,
    },
    standards: [standard],
})

/**
 * Two letter pages on stationery with every drawing feature the engine
 * redraws, and an archive schema in the XMP metadata.
 */
const letterhead = readFileSync(
    resolve(root, 'fixtures/pdf/letterhead-features.pdf'),
)
const letterheadSample: DocumentInput = {
    meta: {
        title: 'Letter on imported stationery',
        lang: 'en',
        xmp: [
            {
                namespace: 'https://example.com/ns/archive/1.0/',
                prefix: 'archive',
                name: 'Archive schema',
                properties: [
                    {
                        name: 'recordId',
                        value: 'R-2026-0042',
                        description: 'The record in the archive',
                    },
                    {
                        name: 'pages',
                        value: 2,
                        description: 'The number of pages',
                    },
                    {
                        name: 'final',
                        value: true,
                        description: 'Whether the letter is final',
                    },
                    {
                        name: 'tags',
                        value: ['letter', 'customer'],
                        description: 'Search tags',
                    },
                ],
            },
        ],
    },
    pages: ['Dear customer,', 'Kind regards'].map((text) => ({
        letterhead: { src: letterhead },
        className: 'p-[30mm]',
        children: [{ t: 'text', text }],
    })),
}

const samples: readonly { name: string; document: DocumentInput }[] = [
    ...corpusDocuments.map(({ name }) => ({
        name,
        document: fixtureDocument(name, 'documents'),
    })),
    { name: 'letterhead', document: letterheadSample },
]

// The corpus engine: the S6 typography documents need the corpus fonts.
const engine = await createEngine({ fonts: corpusFonts, theme: corpusTheme })
let failed = false

for (const flavour of selected) {
    const standard = flavours.get(flavour) as Standard
    const directory = join(out, flavour)
    mkdirSync(directory, { recursive: true })
    const expected = refusals[flavour] ?? {}
    // oxlint-disable-next-line no-await-in-loop -- one flavour after another; its documents render in parallel
    const rendered = await Promise.all(
        samples.map(async ({ name, document }) => {
            const reason = expected[name]
            try {
                const pdf = await engine.render(
                    withStandard(document, standard),
                )
                if (reason !== undefined) {
                    failed = true
                    console.error(
                        `${name} renders as ${standard} now; remove it from the refusals (${reason})`,
                    )
                    return undefined
                }
                const file = join(directory, `${name}.pdf`)
                writeFileSync(file, pdf)
                return file
            } catch (error) {
                const violation =
                    error instanceof RentnerPdfError &&
                    error.code === 'STANDARD_VIOLATION'
                if (reason !== undefined && violation) {
                    console.log(`${name}: refused as ${standard}, ${reason}`)
                } else {
                    failed = true
                    console.error(
                        `${name} fails as ${standard}: ${String(error)}`,
                    )
                }
                return undefined
            }
        }),
    )
    const files = rendered.filter((file) => file !== undefined)
    console.log(
        `veraPDF ${verapdf.version}, flavour ${flavour}: ${files.length} documents`,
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
    // Runs the recipe as the docs show it, in a directory with its XML and
    // stationery.
    const workspace = mkdtempSync(join(tmpdir(), 'rentnerpdf-zugferd-'))
    copyFileSync(
        resolve(root, 'fixtures/zugferd/factur-x.xml'),
        join(workspace, 'factur-x.xml'),
    )
    copyFileSync(
        resolve(root, 'fixtures/pdf/letterhead.pdf'),
        join(workspace, 'letterhead.pdf'),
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
