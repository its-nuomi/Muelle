# Code signing and release publishing

This is the maintainer guide for signing Muelle's Windows binaries and
publishing to WinGet. The public policy (who may commit, review and approve)
is at [muelle.crafter.run/code-signing-policy](https://muelle.crafter.run/code-signing-policy),
built from `muelle/src/data/policies.ts`.

Free code signing is provided by [SignPath.io](https://signpath.io), with a
certificate from the SignPath Foundation.

## Signing modes

`scripts/Get-ReleaseSigningMode.ps1` chooses one of three modes before
anything is built:

| Trigger | Condition | Mode | Result |
|---|---|---|---|
| Tag push `vX.Y.Z` | `SIGNPATH_ORGANIZATION_ID` is not set | **Unsigned** | The release is published without Authenticode signatures. |
| Tag push `vX.Y.Z` | SignPath is configured | **Production** | Uses the `release-signing` policy. The certificate thumbprint must match `SIGNPATH_PRODUCTION_CERTIFICATE_THUMBPRINT`. |
| Actions > Release > *Run workflow* | SignPath is configured | **Test** | Uses the `test-signing` policy. This is an isolated build: it never creates a GitHub release and never uses the updater key. |

The tag must match the workspace version in `Cargo.toml`, or the workflow
stops.

## Repository configuration

| Name | Kind | Purpose |
|---|---|---|
| `SIGNPATH_ORGANIZATION_ID` | variable | SignPath organization. When it is unset, tag pushes stay unsigned. |
| `SIGNPATH_PROJECT_SLUG` | variable | SignPath project. |
| `SIGNPATH_SIGNING_POLICY_SLUG` | variable | Must be `release-signing` for public releases. |
| `SIGNPATH_PRODUCTION_CERTIFICATE_THUMBPRINT` | variable | 40-hex SHA-1 thumbprint of the production certificate, as confirmed in SignPath. |
| `SIGNPATH_API_TOKEN` | secret | API token for submitting signing requests. |
| `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | secrets | Minisign key for the auto-updater signature (`.sig`). The public key is in `apps/settings/src-tauri/tauri.conf.json`. |
| `WINGET_TOKEN` | secret | **Classic** GitHub token with `public_repo` scope, used by WinGetCreate. Fine-grained tokens are not supported. |

## What a signed release does

`.github/workflows/release.yml` sends two signing requests, and each one is
approved by hand in SignPath:

1. **`binaries`** (`.signpath/binaries.xml`): `muelle.exe`,
   `muelle-settings.exe` and `muelle_hook.dll` (the genie's minimize hook,
   loaded into other programs). `scripts/Assert-Authenticode.ps1` then
   verifies all three.
2. **`installer`** (`.signpath/installer.xml`): `Muelle-Setup.exe`, rebuilt
   around the signed programs.

The installer must be signed **before** the updater `.sig` is created. If it
isn't, the auto-updater rejects the update. Each request waits up to one hour
for approval. Native crash symbols (`.pdb`) are kept as a separate 90-day
artifact and are never published.

The artifact configurations in `.signpath/` are copies. To change them, go to
SignPath > Project > Artifact configurations > Edit, using the same slug.

## SBOM and build provenance

Each release attaches `Muelle_<version>_sbom.cdx.json`, a CycloneDX SBOM of
the packages it is built from: the Rust crates in `Cargo.lock` and the
settings app's `pnpm-lock.yaml` (#149). The `sbom` job makes it with Syft
from those two files only.

The installer also gets two Sigstore attestations: build provenance (which
workflow and commit built it) and the SBOM. Anyone can check a download:

```
gh attestation verify Muelle-Setup.exe --repo crafter-station/Muelle
```

They are free for public repositories and need no secret.

## WinGet

`.github/workflows/winget.yml` runs when a release is published, or by hand
with *Submit* enabled. It always validates the manifests and saves them as an
artifact for 30 days, even if submission fails. Submission needs
`WINGET_TOKEN` (see above). If the token is missing or expired, add it and
rerun the same version with *Submit* enabled.

## Checks that run in CI without credentials

The `ci.yml` workflow runs these on every push:

- `scripts/Test-CodeSigning.ps1`: the signing-policy logic.
- `scripts/Test-ReleaseAntivirus.ps1`: the release antivirus verification.
- `scripts/Test-WingetAutomation.ps1`: manifest generation.

None of them uses the network, credentials or trust changes.
