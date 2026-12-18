# CI — macOS builds

`.github/workflows/macos.yml` runs on GitHub Actions for `rowlandwatkins/assetvault`
(branch `master`):

1. `cargo test`
2. `bash build-app.sh release`
3. `ditto -c -k --keepParent target/AssetVault.app AssetVault-<runner>.app.zip`
4. upload the zip as a workflow artifact (14-day retention)

## Status: parked — hosted macOS runners unavailable

As of 2026-12-16 the workflow's `runs-on: macos-14` jobs were **cancelled
immediately with no runner assigned** (on both `push` and `workflow_dispatch`),
even though `assetvault` is a public repository. The workflow now targets
`macos-15`, the current GitHub-hosted Apple silicon image. An `ubuntu-latest` probe job
with the same workflow setup completes normally, so Actions itself is enabled;
the `rowlandwatkins` account has no GitHub-hosted macOS minutes (macOS runners
are billed at 10× and the account's plan/spending limit does not cover them).
The same behaviour was seen in `ambalek/views`.

Local builds on the Mac (`ssh 192.168.1.180`, `bash build-app.sh release`) are
the working path in the meantime.

## Option A — self-hosted runner on the Mac (planned)

The Mac is Apple silicon (arm64), macOS 27, already has the beta Rust toolchain
and Xcode CLT. Register a repo-scoped runner:

```bash
# Registration token: GitHub → repo Settings → Actions → Runners → New self-hosted runner
# (or POST https://api.github.com/repos/rowlandwatkins/assetvault/actions/runners/registration-token with an admin token; valid 1 hour)

mkdir -p ~/actions-runner-assetvault && cd ~/actions-runner-assetvault
curl -fsSL -O https://github.com/actions/runner/releases/download/v2.339.1/actions-runner-osx-arm64-2.339.1.tar.gz
tar xzf actions-runner-osx-arm64-2.339.1.tar.gz

./config.sh \
  --url https://github.com/rowlandwatkins/assetvault \
  --token <TOKEN> \
  --name m1max-assetvault \
  --labels self-hosted,macOS,arm64,assetvault \
  --work _work \
  --unattended --replace

./svc.sh install     # launchd agent, starts at login (no sudo when run as the user)
./svc.sh start
./svc.sh status
```

Then change the workflow to:

```yaml
on:
  push:
    branches: [master]
  workflow_dispatch:
  # do NOT add pull_request: a self-hosted runner would execute untrusted PR code on the Mac

jobs:
  build:
    runs-on: [self-hosted, macOS, arm64, assetvault]
```

Notes:

- The Mac must be awake and online; queued jobs wait for it.
- `_work` under the runner directory keeps the cargo target cache between runs
  (first GPUI build ~5–8 min, later builds fast).
- The runner is scoped to this repository only and lives outside
  `~/development/assetvault`.
- The rest of the workflow is unchanged: `rust-toolchain.toml` selects beta,
  `build-app.sh` uses `codesign`/`plutil`, `ditto` packs the bundle.

## Option B — GitHub-hosted runners later

If the account gets macOS minutes (Pro/Team plan, spending limit, or a
public-repo allowance) the existing `macos-15` workflow works as-is; a
`macos-13` matrix entry can be added for Intel builds.
