/** @jsxImportSource react */
import { memo, useId, useRef, type ReactElement } from 'react'
import type { ViewerDocumentState } from './Types/viewer.ts'
import { isComposing } from './viewer-commands.ts'
import type { ViewerPart } from './viewer-styles.ts'

export const ViewerOpening = memo(function ViewerOpening({
    state,
    part,
}: {
    readonly state: Extract<
        ViewerDocumentState,
        { status: 'opening' | 'password' }
    >
    readonly part: ViewerPart
}): ReactElement {
    const input = useRef<HTMLInputElement>(null)
    const id = useId()
    if (state.status === 'opening') {
        const { loaded, total } = state.progress ?? {}
        return (
            <div role="status" {...part('message', 'loading')}>
                <div>
                    <div>Opening PDF…</div>
                    {loaded !== undefined && (
                        <>
                            <progress
                                {...part('progress')}
                                aria-label="PDF loading progress"
                                max={total}
                                value={total ? loaded : undefined}
                            />
                            <div>
                                {total
                                    ? Math.floor((loaded * 100) / total) + '%'
                                    : Math.ceil(loaded / 1024) + ' KiB'}
                            </div>
                        </>
                    )}
                </div>
            </div>
        )
    }
    const unlock = () => {
        const field = input.current as { value: string } | null
        if (!field) return
        const value = field.value
        field.value = ''
        state.submit(value)
    }
    return (
        <div {...part('message')}>
            <div
                {...part('passwordForm')}
                role="group"
                aria-label="Password-protected PDF"
            >
                <label htmlFor={id}>PDF password</label>
                <input
                    id={id}
                    ref={input}
                    type="password"
                    autoComplete="off"
                    form={id + '-isolated'}
                    aria-invalid={state.incorrect}
                    {...part('input', 'passwordInput')}
                    onKeyDown={(event) => {
                        if (event.key === 'Enter' && !isComposing(event)) {
                            event.preventDefault()
                            unlock()
                        }
                    }}
                />
                {state.incorrect && (
                    <span {...part('error')} role="alert">
                        Incorrect password. Try again.
                    </span>
                )}
                <button
                    type="button"
                    {...part('button', 'passwordButton')}
                    onClick={unlock}
                >
                    Unlock PDF
                </button>
            </div>
        </div>
    )
})
