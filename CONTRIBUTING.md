# Contributing

Issues and pull requests are welcome.

- **Build and test:** `cargo test`, `cargo clippy -- -D warnings`, `shellcheck -S error guest/*.sh guest/*/*.sh scripts/*.sh`.
  CI runs the same on every push and PR.
- **Try it:** `scripts/bundle.sh`, then `open dist/Gnomac.app`. Use your own machine name
  (`GNOMAC_MACHINE=gnomac-dev dist/Gnomac.app/Contents/MacOS/Gnomac setup`) so you don't touch a machine you use.
- **End to end:** `scripts/e2e.sh <machine>` **deletes that machine first**, then provisions it from zero and checks
  GPU, sound, polkit, keyring, network, Flathub and more. Paste its summary into the PR if you change `guest/`.
- **Setup steps** live in `guest/steps.sh` as `check_<id>`/`apply_<id>` pairs and are listed in `src/provision.rs`.
  A step must be idempotent: `check` is true after `apply`, and a rerun changes nothing. Bump a step's assets (or its
  number) to make existing machines rerun it.
- Keep the app native (objc2 + AppKit) and dependency-light.
- By contributing you agree your contribution is licensed under GPL-2.0-or-later.
