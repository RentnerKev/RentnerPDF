export const revisionColors = [
    [213, 56, 143],
    [43, 158, 83],
    [189, 81, 62],
    [116, 83, 207],
] as const

export function containsColor(
    rgba: Uint8ClampedArray,
    [red, green, blue]: readonly [number, number, number],
): boolean {
    let matches = 0
    for (let index = 0; index < rgba.length; index += 16) {
        if (
            Math.abs(rgba[index] - red) < 12 &&
            Math.abs(rgba[index + 1] - green) < 12 &&
            Math.abs(rgba[index + 2] - blue) < 12 &&
            ++matches === 32
        )
            return true
    }
    return false
}
