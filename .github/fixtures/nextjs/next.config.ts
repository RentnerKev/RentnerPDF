import type { NextConfig } from 'next'

// The napi-rs targets of the native bindings in @rentnerkev/pdf.
const targets = [
    'win32-x64-msvc',
    'win32-arm64-msvc',
    'linux-x64-gnu',
    'linux-x64-musl',
    'linux-arm64-gnu',
    'linux-arm64-musl',
]

// The consumer check sets RENTNERPDF_NATIVE_TARGET to the host's target
// (for a deployment: the server's, such as linux-x64-gnu). The output then
// keeps that native binding and the WebAssembly engine and leaves out the
// other five; unset, it keeps all six. Turbopack matches `{a,b}`
// alternatives, but no `!(…)` patterns.
const target = process.env.RENTNERPDF_NATIVE_TARGET
const others = targets.filter((name) => name !== target)

const config: NextConfig = {
    output: 'standalone',
    // Load the package from node_modules at runtime instead of bundling it.
    serverExternalPackages: ['@rentnerkev/pdf'],
    // The consumer check runs tsc itself.
    typescript: { ignoreBuildErrors: true },
    ...(target === undefined
        ? {}
        : {
              outputFileTracingExcludes: {
                  '/*': [
                      `**/@rentnerkev/pdf/dist/native/rentnerpdf.{${others.join(',')}}.node`,
                  ],
              },
          }),
}

export default config
