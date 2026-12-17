# Security Policy

## Supported versions

Security fixes target the latest stable version of `@rentnerkev/pdf` published on npm. Older releases and prereleases are not maintained for security fixes. The version on the default branch may be unreleased.

## Reporting a vulnerability

Use [GitHub's private vulnerability reporting](https://github.com/RentnerKev/RentnerPDF/security/advisories/new) to report suspected vulnerabilities to the repository maintainer, @RentnerKev. Do not disclose vulnerabilities in public issues, pull requests, or discussions before a coordinated disclosure.

Include the affected version or commit, a minimal reproduction or proof of concept (for example a document, font, image or SVG that triggers the problem), the security impact, and any suggested mitigation. Mention the runtime (Node.js, Bun, Deno, browser or edge), operating system, CPU architecture, and whether the native or the WASM build is affected. Share only the information needed to reproduce the issue; remove credentials, personal data, and unrelated private application code.

You receive a first response within 14 days. The maintainer then assesses the report and coordinates the fix and the disclosure with you through the private advisory. The goal is to release a fix and publish the advisory within 90 days of the report. If a fix needs more time, the advisory states the reason and a new date. There is no bug bounty. Please keep the details private until the advisory is published.

## Security model

The [security model](docs/security-model.md) describes which input may be untrusted, how the engine and the viewer handle it, and what your application has to do itself. The [automation guide](.github/AUTOMATION.md#security-findings) sets the deadlines for findings of automated checks.

For ordinary bugs, feature requests, and usage questions, see [Support](.github/SUPPORT.md).
