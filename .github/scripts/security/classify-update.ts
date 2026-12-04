import { fileURLToPath } from 'node:url'
import { isMain, output } from '../lib/runtime.ts'
import {
    heldForReview,
    privilegedActions,
    readWorkflows,
} from './privileged-actions.ts'

export function updateLevel(
    maintainerChanges: string | undefined,
    updateType: string | undefined,
): string {
    if (maintainerChanges !== 'false') return ''
    if (updateType === 'version-update:semver-patch') return 'patch'
    if (updateType === 'version-update:semver-minor') return 'minor'
    return ''
}

if (isMain(import.meta.url)) {
    // The workflows of the trusted base checkout decide which actions are held.
    const held = privilegedActions(
        readWorkflows(
            fileURLToPath(new URL('../../workflows', import.meta.url)),
        ),
    )
    if (heldForReview(process.env.DEPENDENCY_NAMES, held)) {
        console.log(
            '::notice::A privileged workflow runs an updated third-party action; a maintainer reviews this update.',
        )
        output('update-level', '')
    } else {
        output(
            'update-level',
            updateLevel(
                process.env.MAINTAINER_CHANGES,
                process.env.UPDATE_TYPE,
            ),
        )
    }
}
