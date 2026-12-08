import { expect, spyOn, test } from 'bun:test'
import { releaseProvenanceBundle } from '../../scripts/release/provenance.ts'
import {
    publicProvenanceAvailable,
    readPublication,
} from '../../scripts/release/registry.ts'

const digest = Buffer.alloc(64, 42)
const artifact = {
    name: '@rentnerkev/pdf-linux-x64-gnu',
    version: '1.2.3',
    integrity: `sha512-${digest.toString('base64')}`,
}
const commit = 'a'.repeat(40)
const predicateType = 'https://slsa.dev/provenance/v1'
const repository = 'https://github.com/RentnerKev/RentnerPDF'
const ref = 'refs/tags/v1.2.3'
const workflow = { path: '.github/workflows/npm-publish.yml', repository, ref }
const subject = [
    {
        name: 'pkg:npm/%40rentnerkev/pdf-linux-x64-gnu@1.2.3',
        digest: { sha512: digest.toString('hex') },
    },
]
const dependencies = [
    { uri: `git+${repository}@${ref}`, digest: { gitCommit: commit } },
]

function envelope(
    artifactSubject = subject,
    identity = workflow,
    resolvedDependencies = dependencies,
) {
    const statement = {
        _type: 'https://in-toto.io/Statement/v1',
        predicateType,
        subject: artifactSubject,
        predicate: {
            buildDefinition: {
                externalParameters: { workflow: identity },
                resolvedDependencies,
            },
        },
    }
    return {
        attestations: [
            {
                predicateType,
                bundle: {
                    dsseEnvelope: {
                        payloadType: 'application/vnd.in-toto+json',
                        payload: Buffer.from(
                            JSON.stringify(statement),
                        ).toString('base64'),
                    },
                },
            },
        ],
    }
}

test('matches npm-hosted SLSA provenance against the release source, subject and digest', () => {
    const response = envelope()
    expect(releaseProvenanceBundle(response, artifact, commit)).toBe(
        response.attestations[0]!.bundle,
    )
    for (const mismatch of [
        envelope([{ ...subject[0]!, name: 'pkg:npm/other@1.2.3' }]),
        envelope([{ ...subject[0]!, digest: { sha512: 'af'.repeat(64) } }]),
        envelope(subject, { ...workflow, ref: 'refs/heads/main' }),
        envelope(subject, { ...workflow, path: '.github/workflows/build.yml' }),
        envelope(subject, {
            ...workflow,
            repository: 'https://github.com/other/RentnerPDF',
        }),
        envelope(subject, workflow, [
            {
                ...dependencies[0]!,
                uri: 'git+https://github.com/other/RentnerPDF',
            },
        ]),
        envelope(subject, workflow, [
            { ...dependencies[0]!, digest: { gitCommit: 'b'.repeat(40) } },
        ]),
    ])
        expect(() =>
            releaseProvenanceBundle(mismatch, artifact, commit),
        ).toThrow('differs from the verified release')
    expect(
        releaseProvenanceBundle({ attestations: [] }, artifact, commit),
    ).toBeUndefined()
})

test('treats a pending attestation as unavailable and rejects oversized responses', async () => {
    const fetch = spyOn(globalThis, 'fetch')
        .mockResolvedValueOnce(new Response(null, { status: 404 }))
        .mockResolvedValueOnce(new Response('x'.repeat(1024 * 1024 + 1)))
        .mockResolvedValueOnce(Response.json(envelope()))
    try {
        expect(await publicProvenanceAvailable(artifact, commit)).toBe(false)
        await expect(
            publicProvenanceAvailable(artifact, commit),
        ).rejects.toThrow('size limit')
        expect(await publicProvenanceAvailable(artifact, commit)).toBe(true)
        expect(fetch).toHaveBeenLastCalledWith(
            'https://registry.npmjs.org/-/npm/v1/attestations/@rentnerkev%2Fpdf-linux-x64-gnu@1.2.3',
            expect.objectContaining({ redirect: 'error' }),
        )
    } finally {
        fetch.mockRestore()
    }
})

test('an absent candidate is eligible only after its package exists', async () => {
    const { name } = artifact
    const fetch = spyOn(globalThis, 'fetch')
        .mockResolvedValueOnce(new Response(null, { status: 404 }))
        .mockResolvedValueOnce(new Response(null, { status: 404 }))
        .mockResolvedValueOnce(new Response(null, { status: 404 }))
        .mockResolvedValueOnce(
            Response.json({
                name,
                'dist-tags': { bootstrap: '0.0.1' },
                versions: { '0.0.1': { name, version: '0.0.1' } },
            }),
        )
    try {
        await expect(readPublication(artifact, commit)).rejects.toThrow(
            `Missing public npm package ${name}`,
        )
        expect(await readPublication(artifact, commit)).toEqual({
            published: undefined,
            latest: undefined,
            available: false,
        })
    } finally {
        fetch.mockRestore()
    }
})
