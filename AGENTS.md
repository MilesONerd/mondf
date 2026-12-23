# Rules for AI agents

Read [CONTRIBUTING.md](CONTRIBUTING.md) and [docs/specification.md](docs/specification.md) first.
Everything in CONTRIBUTING.md applies to you.

## Dependencies

- Before using a new dependency in any ecosystem, even one you were asked to install: check that it
  exists, look for warning signs, find its repository, show the findings and get explicit approval.
- Flag every new transitive dependency and show the available data about it.
- Downloads, stars, activity and reputation are indicators, not proof of security. Never present a
  risk assessment as a certification.

## Changes

- Deliver changes as patches (`git format-patch`) with Conventional Commits messages.
- Never overwrite or delete user files without `--force` and a backup.
- Do not add templates, package installation, secrets handling, hooks or Windows support.
- Do not push, tag or publish releases.

## Reporting

State what you did not test or verify. Never claim a check passed if you did not run it.
