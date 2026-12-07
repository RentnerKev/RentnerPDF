// Waits for a promise without failing the test on its rejection.

/** Settles `promise` to its rejection error, or `undefined` once it resolves. */
export const settle = async (promise: Promise<unknown>): Promise<unknown> =>
    promise.then(
        () => undefined,
        (error: unknown) => error,
    )
