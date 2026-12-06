function loadLibrary(path) {
    return require(path)
}

function loadOptionalBinding(target) {
    // Keep literal requires inside the try so file tracers can find the
    // installed package and treat missing platform variants as optional.
    try {
        switch (target) {
            case 'win32-x64-msvc':
                return require('@rentnerkev/pdf-win32-x64-msvc')
            case 'win32-arm64-msvc':
                return require('@rentnerkev/pdf-win32-arm64-msvc')
            case 'linux-x64-gnu':
                return require('@rentnerkev/pdf-linux-x64-gnu')
            case 'linux-x64-musl':
                return require('@rentnerkev/pdf-linux-x64-musl')
            case 'linux-arm64-gnu':
                return require('@rentnerkev/pdf-linux-arm64-gnu')
            case 'linux-arm64-musl':
                return require('@rentnerkev/pdf-linux-arm64-musl')
            default:
                throw new Error(`Unsupported native target ${target}`)
        }
    } catch (error) {
        throw new Error(`Cannot load @rentnerkev/pdf-${target}`, {
            cause: error,
        })
    }
}

function loadLocalBinding(target) {
    const binary = `rentnerpdf.${target}.node`
    // This file exists for local builds. Published installs use the literal
    // package references above for tracing and don't ship co-located addons.
    const path = process.getBuiltinModule('path').join(__dirname, binary)
    return loadLibrary(path)
}

module.exports = { loadLibrary, loadOptionalBinding, loadLocalBinding }
