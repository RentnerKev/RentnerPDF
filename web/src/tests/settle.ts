// Waits for a promise without failing the test on its rejection.

/** Settles `promise` to its rejection error, or `undefined` once it resolves. */
export async function settle(promise: Promise<unknown>): Promise<unknown> {
    return promise.then(
        () => undefined,
        (error: unknown) => error,
    )
}
