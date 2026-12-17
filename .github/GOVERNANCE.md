# Governance

RentnerPDF has one maintainer. This page explains who decides, who has access and what happens when the maintainer is unavailable.

## Roles

| Role        | Who                                       | Responsibilities                                                                                                                                                                                                                                   |
| ----------- | ----------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Maintainer  | @RentnerKev                               | Decides on scope, public API and releases. Triages issues, reviews and merges pull requests, handles vulnerability reports, approves npm publications and manages access.                                                                          |
| Contributor | Anyone who opens an issue or pull request | Follows the [Code of Conduct](CODE_OF_CONDUCT.md) and the [contribution guide](CONTRIBUTING.md), adds tests for changed behavior and answers review comments.                                                                                      |
| Automation  | GitHub Actions, Dependabot and autofix.ci | Runs the checks, proposes dependency updates and applies formatting. It can approve and merge only verified minor and patch updates that meet the [Dependabot policy](AUTOMATION.md#dependabot-policy). All other pull requests need a maintainer. |

## Access to sensitive resources

| Resource                                                             | Access      |
| -------------------------------------------------------------------- | ----------- |
| Repository administration, branch protection and GitHub environments | @RentnerKev |
| Private vulnerability reports and security advisories                | @RentnerKev |
| Approval of npm publications in the `npm-publish` environment        | @RentnerKev |
| Ownership of `@rentnerkev/pdf` and its six platform packages on npm  | @RentnerKev |

Update this table in the same pull request that changes who has access.

## Decisions

Proposals start as GitHub issues or pull requests, so anyone can comment. The maintainer makes the final decision and records the reason there. Larger changes to the API, the document format or the architecture need an issue before the implementation.

Releases follow [Semantic Versioning](https://semver.org). A breaking change to a stable API waits for the next major version. The [roadmap](../docs/roadmap.md) describes the direction for the next year.

## Granting access

Nobody receives write access or a higher permission automatically. Before granting it, the maintainer:

1. reviews the person's contributions to this repository and their conduct in issues and reviews,
2. confirms that their GitHub account, and their npm account if needed, uses two-factor authentication,
3. grants the lowest permission that the task needs and adds the person to the table above.

The maintainer removes access that is no longer needed. If an account may be compromised, its access is removed first and the incident is investigated afterwards.

## Continuity

An arrangement exists that lets a trusted person take over the repository and the npm packages if the maintainer becomes permanently unavailable. They can then handle issues, accept changes and publish releases. The person and the procedure are not published, because that would make them a target.

The [MIT license](../LICENSE) also allows anyone to continue the project as a fork.
