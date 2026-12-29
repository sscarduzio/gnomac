# Releasing

0. When the engine changed (the window, Linux's virtual machine, graphics, network: branch `open-base`), make its file first. GitHub's Macs are too
   small and too old to build it, so a Mac with that branch, Homebrew and macOS 27 does (2 GB, about 15 minutes):
   - Commit and push `open-base`, then run its `./engine.sh`. It builds from the sources pinned in that commit only, and leaves `engine-<commit>.tar.xz`
     and `.sha256`. The same commit and tools give the same file, so somebody else can check it. `VERSIONS` inside lists every source and tool.
   - Copy the `.sha256` to `engine.sha256` here and test: `ENGINE=<the file> scripts/bundle.sh`, then `scripts/app-check.sh` with a copy of a machine.
   - Publish it: `gh release create engine-<commit> engine-<commit>.tar.xz --repo sscarduzio/gnomac --target <commit> --prerelease --latest=false`.
     **`--latest=false` matters**: every installed Gnomac asks GitHub for the latest release to offer an update. Then commit `engine.sha256`.
1. Set `version` in `Cargo.toml` and write its section in [CHANGELOG.md](../CHANGELOG.md) (`## <version> - <date>`; CI fails without it), commit, then `git tag v<version> && git push origin v<version>`.
   Run the end-to-end scripts on that commit first ([e2e.md](e2e.md)).
2. `.github/workflows/release.yml` runs all of CI and the Fedora canary (a red one stops the release), downloads the engine and checks it against `engine.sha256`, builds `Gnomac.app` (arm64), makes `Gnomac-<version>.dmg` and its
   `.sha256`, and publishes a GitHub Release with that section as its text (`scripts/release-notes.sh`), the requirements, how the build is signed, and a link to all changes. Its safety rails:
   - The release **fails** unless the app is signed with the Gnomac certificate (`GNOMAC_REQUIRE_CERT=1` in
     `scripts/bundle.sh`, then a check that the designated requirement names it). An ad-hoc build would reset every
     user's camera, microphone, Accessibility and Full Disk Access permissions.
   - The signing keys are imported only after the engine's download, `cargo build` and `brew install`, and the temporary keychains are
     deleted at the end even when a step fails. Actions are pinned to commit SHAs.
   - The `.sha256` is computed after the last change to the DMG (signing and stapling modify it), and the release
     note says what was actually done (Gnomac certificate, Developer ID, notarized).
   - The Homebrew cask is updated by a job of its own, with the checksum from the published `.sha256`. Without
     `TAP_GITHUB_TOKEN` it ends with a warning on the run's page; when it fails, "Re-run failed jobs" repeats only that.
     It fails if the cask's `version`/`sha256` lines weren't found; with nothing to change it passes.

3. Changes under `guest/` (setup, session) reach existing machines when the user accepts the "Update the … machine" prompt that the new version shows at launch, or presses Repair / Update System. Say what changed for
   them in CHANGELOG.md.
4. Screenshots in `docs/screenshots/` (used by README and docs/guide.md): retake them when a page changes.
   `GNOMAC_PAGE=<n> dist/Gnomac.app/Contents/MacOS/Gnomac` opens on page n; capture with `screencapture -o -l<window id>`.

`.github/workflows/canary.yml` runs weekly (and on PRs touching what it builds): in `fedora:44` and
`fedora:45` containers on arm64 it installs setup's build packages, builds the patched viewer from mutter's current
SRPM with `guest/mdk/build.sh` (also with the source from Fedora's build system), and builds the uint8 layer; for KDE it
installs setup's packages, builds the key helper and checks that KWin still takes the options Gnomac starts it with. Red means the next Repair on that Fedora would fail:
refresh the patches. When adding a Fedora, add it there and to `steps_well_formed` (the extension's shell-version).

CI runs `cargo clippy -- -D warnings` with the Rust version pinned in `rust-toolchain.toml` (1.100.1), which rustup
also uses locally. To move to a newer Rust, change it there and fix the lints it adds in the same commit.

## Optional secrets (Settings → Secrets and variables → Actions)
Each step is skipped when its secrets are missing.

| Secret | Used for |
|---|---|
| `GNOMAC_SIGN_P12` | **required**: base64 of the "Gnomac Self-Signed" code-signing key (.p12). macOS ties users' camera/mic/Accessibility/data permissions to this certificate, so they survive updates and no other app can claim them. Losing it means every user grants them again once. |
| `GNOMAC_SIGN_PASSWORD` | its .p12 password |
| `DEVELOPER_ID_CERT_P12` | base64 of a "Developer ID Application" certificate + key exported as .p12 (`base64 -i cert.p12 \| pbcopy`) |
| `DEVELOPER_ID_CERT_PASSWORD` | the .p12 export password |
| `APPLE_ID` | Apple ID email of the developer account (notarization) |
| `APPLE_TEAM_ID` | 10-character team ID |
| `APPLE_APP_PASSWORD` | app-specific password from appleid.apple.com |
| `TAP_GITHUB_TOKEN` | updates `Casks/gnomac.rb` in `<owner>/homebrew-tap` |

**Switching to Developer ID resets permissions once for every user.** macOS stored each grant against the
designated requirement of the build the user allowed (the Gnomac Self-Signed leaf certificate). A Developer ID
build has a different requirement, so on the first launch of that version every user allows the camera,
microphone, Accessibility and Full Disk Access again. There is no way around it; say so in that release's notes.
After that, grants survive Developer ID updates the same way.

**Local Network is different.** macOS keeps the answer by the signature, but recognizes the running app by its build ID (`LC_UUID`), which changes with
every build. It looks the ID up in the installed copy, so with several copies of Gnomac on one Mac (a release in `/Applications`, a build in `dist/`)
it can refuse one that is allowed, with "No route to host" (seen on macOS 27.0.1, 2026-12-23: its log says "allowed by preference … but received prompt"
when it notices). Don't give every build the same ID: Apple asks for a unique one ([TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy)).

With the certificate, the app is signed with the hardened runtime (with the camera and microphone entitlements;
the capture runs in-process); with the Apple ID secrets as well, the DMG is notarized and stapled.

`TAP_GITHUB_TOKEN`: a **fine-grained personal access token**, resource owner = you, repository access = **only
`homebrew-tap`**, repository permissions: **Contents: Read and write** (Metadata: read is added automatically).
Nothing else. Without it, update the cask by hand: set `version` and `sha256` (from the release's `.sha256`).

## Homebrew cask
The tap lives at `github.com/<owner>/homebrew-tap`, file `Casks/gnomac.rb`:
```ruby
cask "gnomac" do
  version "0.1.0"
  sha256 "<sha256 of the DMG>"

  url "https://github.com/sscarduzio/gnomac/releases/download/v#{version}/Gnomac-#{version}.dmg"
  name "Gnomac"
  desc "Full Linux desktop on your Mac"
  homepage "https://github.com/sscarduzio/gnomac"

  depends_on arch: :arm64
  depends_on macos: :golden_gate

  app "Gnomac.app"

  zap trash: [
    "~/Library/Application Support/gnomac",
    "~/Library/LaunchAgents/dev.gnomac.login.plist",
    "~/Library/Logs/gnomac.log",
  ]
end
```
Submitting to the official `homebrew/cask` is a separate decision (it expects signed, notable apps).
