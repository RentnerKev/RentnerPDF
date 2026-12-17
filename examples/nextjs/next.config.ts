import type { NextConfig } from 'next'

const config: NextConfig = {
    // The server loads the native engine from node_modules at runtime.
    serverExternalPackages: ['@rentnerkev/pdf'],
}

export default config
