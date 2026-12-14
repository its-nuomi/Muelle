# Contributing to Muelle

Keep Muelle lightweight, responsive, and respectful of the user's Windows settings.

## Before you start

Search existing issues and PRs. For a new feature or a large architectural change,
discuss the problem in an issue first. Keep each PR focused on one problem and
follow the existing architecture; avoid unrelated refactoring or new dependencies
without a clear benefit. See the [README](README.md#try-it-on-windows) for setup.

## Explain your contribution

Use this structure in your issue or PR:

| Part | Include |
| --- | --- |
| Problem | Reproduction steps, expected/actual behavior, Muelle version and Windows build. For bugs, Settings → Copy diagnostics, or your `%APPDATA%\Muelle\config.json` with your location and user name removed (the bug report form says how). Link the issue in a PR. |
| Solution | What changes, why this approach, and any limitations or compatibility impact. |
| Verification | Exact test commands and results, plus relevant manual checks. State what you could not test. |
| Evidence | Before/after screenshots for visual changes; a short video for hover, dragging or animation issues. For logic changes, test results or relevant logs are sufficient. |

Check Windows 10/11, display scaling, multiple monitors, themes and energy saver
when relevant. Remove credentials and personal information from logs and media.

## Code and performance

- Keep blocking I/O, slow shell calls and expensive work off the UI thread.
- Prefer system events and cached data over polling. Bound allocations, network
  requests, timeouts and retries; avoid repeated work in rendering and input paths.
- Disabled features must stop their unnecessary work. Release timers, hooks,
  subscriptions, handles and GPU resources when they are no longer needed.
- Preserve Windows preferences and other apps' behavior. Restore any system state
  Muelle temporarily changes, including relevant exit and uninstall paths.
- Handle errors without crashing or silently inventing data. Keep shared logic in
  the appropriate module and update existing translations when changing UI text.

For performance-sensitive changes, compare release builds under the same workload
and hardware. Report the relevant before/after CPU, memory, GPU, latency or network
activity, including idle behavior. Explain tradeoffs; do not claim an improvement
without evidence.

## Checks before submitting

From the repository root, with the toolchain used by [CI](.github/workflows/ci.yml):

```powershell
pnpm --dir apps/settings install --frozen-lockfile
pnpm --dir apps/settings test
pnpm --dir apps/settings build
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
```

Build Settings before workspace checks: its frontend is embedded by the Rust app.
Add a regression test for bug fixes where practical; test observable behavior.
Use focused tests while developing. Documentation-only changes need link and
wording checks, not a full application rebuild.

For website changes, also run `pnpm --dir muelle install --frozen-lockfile` and
`pnpm --dir muelle build`. Update the changelog for user-visible app changes.
For installer or release changes, run the relevant PowerShell checks listed in CI.
