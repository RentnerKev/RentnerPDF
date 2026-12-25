// Command-line flags of the automation scripts: `--flag <value>` pairs read
// from the arguments after the script name.

/**
 * The value after every occurrence of `flag`, in order; `''` when the flag
 * is the last argument.
 */
export function flagValues(args: readonly string[], flag: string): string[] {
    return args.flatMap((arg, index) =>
        arg === flag ? [args[index + 1] ?? ''] : [],
    )
}

/**
 * The value after the first occurrence of `flag`; `undefined` without the
 * flag or when it is the last argument.
 */
export function flagValue(
    args: readonly string[],
    flag: string,
): string | undefined {
    const index = args.indexOf(flag)
    return index === -1 ? undefined : args[index + 1]
}
