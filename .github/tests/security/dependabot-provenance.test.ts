import { describe, expect, test } from 'bun:test'
import { eligibleDependabot } from '../../scripts/security/dependabot-provenance.ts'
import { provenance } from './support/provenance.ts'

describe('privileged automation provenance', () => {
    test('accepts exactly one verified minor or patch marker', () => {
        const input = provenance()
        expect(eligibleDependabot(input)).toBe(true)
        input.artifacts[0].name = input.artifacts[0].name.replace(
            '-patch',
            '-minor',
        )
        expect(eligibleDependabot(input)).toBe(true)
        input.artifacts[0].name = input.artifacts[0].name.replace(
            '-minor',
            '-major',
        )
        expect(eligibleDependabot(input)).toBe(false)
    })
    test('rejects stale attempts and changed current heads', () => {
        const input = provenance()
        input.run.run_attempt = 3
        expect(eligibleDependabot(input)).toBe(false)
        const changed = provenance()
        changed.pr.head.sha = 'd'.repeat(40)
        expect(eligibleDependabot(changed)).toBe(false)
    })
    test('rejects workflow spoofing and PR-modified metadata definitions', () => {
        const input = provenance()
        input.run.workflow_id = 10
        expect(eligibleDependabot(input)).toBe(false)
        const path = provenance()
        path.run.path = '.github/workflows/evil.yml'
        expect(eligibleDependabot(path)).toBe(false)
        const changed = provenance()
        changed.sourceWorkflow = 'upload forged marker'
        expect(eligibleDependabot(changed)).toBe(false)
    })
    test('rejects forks, reruns by humans and unverified commits', () => {
        const fork = provenance()
        fork.pr.head.repo.full_name = 'attacker/fork'
        expect(eligibleDependabot(fork)).toBe(false)
        const rerun = provenance()
        rerun.run.triggering_actor.login = 'someone'
        expect(eligibleDependabot(rerun)).toBe(false)
        const commit = provenance()
        commit.commits[0].commit.verification.verified = false
        expect(eligibleDependabot(commit)).toBe(false)
    })
    test('rejects duplicate, expired, wrong-run and unverifiable artifacts', () => {
        const duplicate = provenance()
        duplicate.artifacts.push({ ...duplicate.artifacts[0] })
        duplicate.totalArtifacts = 2
        expect(eligibleDependabot(duplicate)).toBe(false)
        const expired = provenance()
        expired.artifacts[0].expired = true
        expect(eligibleDependabot(expired)).toBe(false)
        const wrongRun = provenance()
        wrongRun.artifacts[0].workflow_run.id = 43
        expect(eligibleDependabot(wrongRun)).toBe(false)
        const digest = provenance()
        digest.artifacts[0].digest = ''
        expect(eligibleDependabot(digest)).toBe(false)
    })
})
