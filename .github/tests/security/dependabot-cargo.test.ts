import { describe, expect, test } from 'bun:test'
import {
    cargoUpdatePaths,
    eligibleCargoPullRequest,
} from '../../scripts/security/dependabot-cargo.ts'
import { provenance } from './support/provenance.ts'

describe('Dependabot Cargo synchronization', () => {
    test('requires the current open same-repository Cargo pull request', () => {
        const { pr, repository } = provenance()
        pr.head.ref = 'dependabot/cargo/core/routine-updates-example'
        expect(eligibleCargoPullRequest(pr, pr, repository)).toBe(true)
        expect(
            eligibleCargoPullRequest(pr, { ...pr, draft: true }, repository),
        ).toBe(false)
        expect(
            eligibleCargoPullRequest(
                pr,
                { ...pr, user: { login: 'contributor' } },
                repository,
            ),
        ).toBe(false)

        const stale = {
            ...pr,
            head: { ...pr.head, sha: 'd'.repeat(40) },
        }
        expect(eligibleCargoPullRequest(pr, stale, repository)).toBe(false)
        const fork = {
            ...pr,
            head: { ...pr.head, repo: { full_name: 'contributor/fork' } },
        }
        expect(eligibleCargoPullRequest(pr, fork, repository)).toBe(false)
        const bun = provenance().pr
        expect(eligibleCargoPullRequest(bun, bun, repository)).toBe(false)
    })

    test('limits synchronization to modifications of product Cargo inputs', () => {
        expect(cargoUpdatePaths('M\0core/Cargo.lock\0')).toBe(true)
        expect(
            cargoUpdatePaths('M\0core/Cargo.toml\0M\0core/Cargo.lock\0'),
        ).toBe(true)
        expect(
            cargoUpdatePaths(
                'M\0core/Cargo.lock\0M\0core/.cargo/config.toml\0',
            ),
        ).toBe(false)
        expect(
            cargoUpdatePaths('M\0core/Cargo.lock\0M\0tools/fuzz/Cargo.lock\0'),
        ).toBe(false)
        expect(cargoUpdatePaths('D\0core/Cargo.lock\0')).toBe(false)
        expect(cargoUpdatePaths('')).toBe(false)
    })
})
