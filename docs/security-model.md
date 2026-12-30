# Security model

This page explains which input RentnerPDF treats as untrusted, why its security goals hold and which risks remain. It describes `main` as of 2026-12-22, including the PDF viewer and the live preview. The [architecture](architecture.md) explains the components. Report vulnerabilities through the [security policy](../SECURITY.md).

## Security goals

1. Untrusted documents, images, SVGs, fonts and PDFs cannot run code or corrupt memory in the process that handles them.
2. They cannot make the engine or the viewer read files or contact servers.
3. With suitable limits and a timeout, one document cannot exhaust the memory or CPU of a server.
4. Text supplied by users cannot change the structure of a PDF or run as script in the page that shows it.
5. A published package can be traced to the commit and the workflow that built it.

## Trust boundaries

| Side               | Trusted                                                                                       | Untrusted                                                                                                           |
| ------------------ | --------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------- |
| Engine             | Engine options, limits, theme files on disk, component code, `RENTNERPDF_NATIVE_LIBRARY_PATH` | Document content, class names, images, SVGs, letterheads, attachments, fonts and the PDFs of a page export or merge |
| PDF viewer         | The application, its PDF URL and the worker script                                            | Everything in the opened PDF, including links, form fields, fonts and images                                        |
| Live preview route | The route code of the application                                                             | The document data and the preview request sent by the browser                                                       |
| Signing            | The signing and timestamp callbacks and the trusted certificates                              | The response of the timestamp service, until it is verified                                                         |
| Build and release  | Reviewed code on `main`, pinned toolchains and actions                                        | Pull request code, titles and branch names, and dependency updates                                                  |

The main boundaries are the bindings between JavaScript and Rust, the message channel between a page and its worker, and the step from a pull request to `main`.

## Threats and controls

| Threat                                                     | Controls                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| ---------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Memory corruption by a malformed font, image or PDF        | All parsers are written in safe Rust. Unsafe operations exist only in the few modules that call Node-API or the WebAssembly host. These modules offer safe functions to the rest of the crate, which forbids `unsafe`. Clippy requires a `SAFETY` comment for every `unsafe` block. In browsers, the code also runs in the WebAssembly sandbox.                                                                                                   |
| Decompression bombs and oversized documents                | [Resource limits](usage.md#resource-limits) are active by default. The sizes of images and web fonts are checked before decoding, and the work of a PDF is measured before it is opened. The viewer accepts at most 128 MiB per file and 16 megapixels per drawn page, and limits the work for each page.                                                                                                                                         |
| Endless work through cycles, deep nesting or layout        | Reference cycles and deep nesting are rejected. Every layout step places content or moves to the next page. `AbortSignal` cancels a render, and the viewer stops its worker.                                                                                                                                                                                                                                                                      |
| Server-side request forgery and reading local files        | The engine has no file or network access and accepts assets only with their content, as bytes or `data:` URLs. SVGs load nothing outside their own markup. `themeFromCssFile()` reads only CSS files below its root directory and from `@rentnerkev` packages.                                                                                                                                                                                    |
| XML entity expansion and external entities                 | The XML reader of SVGs, of [`openInvoice()`](usage.md#received-invoices), of [`readXmlInvoice()`](usage.md#read-invoice-xml), of [`validateXmlInvoice()`](usage.md#validate-invoice-xml) and of `renderXmlInvoice()` rejects document type declarations. Invoice XML and other attachments are embedded without being parsed, and `getInvoiceFile()` returns the XML of a PDF without parsing it, under the unchecked name that the PDF gives it. |
| Injection into the PDF                                     | Text, metadata, links and attachment names are validated and written through typed functions that escape them. Links allow only `#id`, `http`, `https`, `mailto` and `tel`.                                                                                                                                                                                                                                                                       |
| Script in an opened PDF attacking the page                 | The viewer draws pixels and creates its interface with React, without inserting HTML. It ignores JavaScript, launch and submit actions. Links allow only `http`, `https`, `mailto` and `tel`, and open without access to the page.                                                                                                                                                                                                                |
| A harmful file embedded in an invoice                      | The viewer never opens or previews it and [saves it](usage.md#invoice-data) only on a click, under the name on the button. The name is a single path component without control and bidirectional characters. Only the MIME types of EN 16931 are used, any other file is saved as binary data. External addresses are shown as text. The content is not scanned.                                                                                  |
| Content of omitted pages in an exported PDF                | [`exportPages()`](usage.md#export-pages-of-a-pdf) copies only what the exported pages use. It removes references to other pages and their annotations, form fields and bookmarks. [`mergePdfs()`](usage.md#merge-pdfs) does the same for every file. Attached files stay behind. Shared lists of fonts and images keep the entries in use, or all of them if the content of a page cannot be decoded.                                             |
| Form data sent to the server of another file after merging | In a merged PDF, a button that submits a form names only the fields of its own file. A button that would submit the whole PDF is removed. Scripts in fields are not changed.                                                                                                                                                                                                                                                                      |
| Bypassing the restrictions of an encrypted PDF             | The page export, merging, [`openInvoice()`](usage.md#received-invoices) and `getInvoiceFile()` refuse encrypted files.                                                                                                                                                                                                                                                                                                                            |
| Readable content in a PDF with a password                  | [Encryption](usage.md#password-and-permissions) covers every string and stream, metadata and attachments included, with AES-256 and random keys of its own for each file, from the random numbers of the runtime. The hash of the password is the slow one of PDF 2.0. Error messages never contain passwords, and documents that forbid encryption fail instead of losing it silently.                                                           |
| A crash that takes down the server                         | The native binding turns a panic into an `INTERNAL` error. After a WebAssembly trap, the next call starts a new instance. Nesting limits protect the stack.                                                                                                                                                                                                                                                                                       |
| Forged messages to a worker                                | The viewer worker accepts messages only from the page that created it. Both worker protocols ignore unknown messages.                                                                                                                                                                                                                                                                                                                             |
| Exposure of a signing key                                  | The key stays in the application or its key service. The package passes a digest to the callback and receives a signature.                                                                                                                                                                                                                                                                                                                        |
| Compromised dependency                                     | The shipped packages contain no third-party Rust crates and have no npm runtime dependencies, and CI rejects new ones. React and the signing libraries are optional peers. Lockfiles, toolchains and actions are pinned.                                                                                                                                                                                                                          |
| Tampered release                                           | Releases are published through OIDC from a protected environment with manual approval. [Signed provenance](../.github/AUTOMATION.md#verify-release-signatures) names the source commit and the workflow.                                                                                                                                                                                                                                          |
| Malicious pull request                                     | Workflows that run pull request code have read-only tokens and no secrets. Workflows with write access run only code from `main`.                                                                                                                                                                                                                                                                                                                 |

## Design principles

- **Safe defaults.** Limits are active without configuration. Unknown fields and node types are errors.
- **Small attack surface.** The Rust engine receives bytes and returns bytes. It starts no processes and reads no environment variables.
- **Complete checks.** JSON, JSX, functions and React markup reach the same validation before layout. Limits also apply to cached assets.
- **Allowlists.** Link schemes, markup elements, attachment names and theme imports accept known values and reject the rest.
- **Least privilege.** Workflow tokens are read-only by default, and only the publishing job can obtain an npm credential.
- **Isolation.** Every engine has its own fonts, limits and caches. The viewer runs in a worker of its own.
- **Open design.** No protection depends on a secret. The code, the checks and the release process are public.

## Common implementation errors

| Weakness                             | How it is prevented or found                                                                                                  |
| ------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------- |
| Out-of-bounds access, use after free | Safe Rust. Bounds checks stay active in release builds, so a wrong offset ends in an error or a panic.                        |
| Panics on untrusted input            | Clippy denies `unwrap`, `expect` and `panic` in the library. Fuzzing searches for the remaining cases, such as a wrong index. |
| Uncontrolled resource use            | Resource limits and cancellation, with tests for hostile SVGs and malformed PDFs.                                             |
| Cross-site scripting                 | No `innerHTML`, `eval` or generated scripts in the package. CodeQL checks the TypeScript code.                                |
| Path traversal                       | Attachment names are a single path component. Theme imports are checked after symbolic links are resolved.                    |
| Workflow injection                   | Titles and other event data are passed as environment variables. actionlint and zizmor check every workflow.                  |
| Leaked credentials                   | Secret scanning with push protection, Gitleaks and the rules for [credentials](../.github/AUTOMATION.md#credentials).         |

Thirteen fuzz targets cover the parsers for documents, markup, SVG, images, fonts, themes, PDFs and invoice XML, and the page export with merging and encryption. They run for 60 seconds each on affected changes, and longer on demand. CI also runs CodeQL, dependency audits and the regression tests for earlier findings. The [automation guide](../.github/AUTOMATION.md#security-findings) sets the deadlines for new findings.

## What your application has to do

- Set limits that fit your documents. The defaults allow very large ones, up to 100,000 pages.
- Pass `signal: AbortSignal.timeout(…)` for untrusted documents. The engine has no time limit of its own.
- Check access rights, file sizes and request rates in your routes, including the route of the live preview.
- Validate a URL before your server downloads an asset for a document.
- Do not pass a buffer that something else still writes to, such as a pending `fs.read`.
- Treat component code and `dangerouslySetInnerHTML` as trusted code. Do not fill them with input from users.
- Use `limits: 'unlimited'` only for your own data.

## Known risks

- **Time:** a render stops only between pages, paragraphs and assets. A single expensive step can run past the timeout.
- **Panics:** an undiscovered panic ends one native render with an error. In WebAssembly it also discards the engine instance, which is created again on the next call.
- **Buffers in use:** the native engine reads a `Uint8Array` in place, during a synchronous call or while an asynchronous one copies it. JavaScript cannot change the bytes meanwhile, but other native code can, and Rust does not define the result of such a race. The engine cannot detect this.
- **Own parsers:** the engine uses its own parsers instead of widely used libraries. This reduces the supply-chain risk, but fewer people have reviewed them.
- **Downloaded PDFs:** the viewer does not clean files. Downloading returns the original PDF with any scripts in it, and printing opens it in the browser's own PDF viewer.
- **Passwords of a PDF:** whoever has the file can try passwords without a limit, so a short one protects little. Permissions are only a request to the reader. The encryption shows the number and sizes of the objects of a file, such as its pages, fonts and images, and does not detect every change to the encrypted bytes, because PDF 2.0 has no authentication for them. The AES and SHA-2 code is not written for constant time: do not encrypt PDFs on a machine where others can measure its caches.
- **Old PDF encryption:** the viewer opens files protected with RC4 and MD5, because such files exist. This encryption does not protect their content reliably.
- **Single maintainer:** nobody else reviews the maintainer's changes. Automated checks reduce this risk but do not replace a second person.

## Reviews

The maintainer reviewed the threat model against every entry point of the engine on 2026-12-01 and fixed the findings. The [review](https://github.com/RentnerKev/RentnerPDF/blob/9f0cdd7508bc263375f758788836a95b12ee02d3/docs/planning/07-security.md#security-review-phase-7) covers the engine before the PDF viewer existed. The viewer and the live preview have tests, and the viewer has a fuzz target, but neither has had a comparable review yet. Nobody outside the project has audited the code.

Update this page when a change adds an entry point for untrusted input or moves a trust boundary.
