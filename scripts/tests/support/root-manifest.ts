/** The fields of the root `package.json` that the release scripts read. */
export const rootManifest = {
    name: '@rentnerkev/pdf',
    version: '1.2.3',
    private: true,
    workspaces: ['web/playground'],
    description: 'PDF engine',
    license: 'MIT',
    type: 'module',
    exports: { '.': { types: './dist/index.d.ts', import: './dist/index.js' } },
    files: ['dist', 'README.md', 'LICENSE'],
    engines: { node: '>=22.14.0', bun: '>=1.4.0' },
    scripts: { build: 'bun run build:native' },
    devDependencies: { typescript: '7.0.2' },
    packageManager: 'bun@1.4.5',
    repository: {
        type: 'git',
        url: 'git+https://github.com/RentnerKev/RentnerPDF.git',
    },
    homepage: 'https://github.com/RentnerKev/RentnerPDF',
    bugs: { url: 'https://github.com/RentnerKev/RentnerPDF/issues' },
    publishConfig: { access: 'public', registry: 'https://registry.npmjs.org' },
    native: {
        binaryName: 'rentnerpdf',
        targets: [
            'x86_64-pc-windows-msvc',
            'aarch64-pc-windows-msvc',
            'x86_64-unknown-linux-gnu',
            'x86_64-unknown-linux-musl',
            'aarch64-unknown-linux-gnu',
            'aarch64-unknown-linux-musl',
        ],
    },
}
