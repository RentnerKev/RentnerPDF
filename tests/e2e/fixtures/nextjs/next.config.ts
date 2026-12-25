import type { NextConfig } from 'next'

const config: NextConfig = {
    output: 'standalone',
    // Load the package from node_modules at runtime instead of bundling it.
    serverExternalPackages: ['@rentnerkev/pdf'],
    // The consumer check runs tsc itself.
    typescript: { ignoreBuildErrors: true },
}

export default config
