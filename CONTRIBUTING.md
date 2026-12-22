# Contributing

Issues and pull requests are welcome.

- **Build and test:** `cargo fmt --check`, `cargo test`, `cargo clippy --all-targets -- -D warnings`,
  `shellcheck -S warning guest/*.sh guest/*/*.sh scripts/*.sh`, `ruff check --select F,E9 guest scripts`,
  `python3 scripts/test_sinkauth.py`, `python3 scripts/test_clip_sink.py`. CI runs the same on every push and PR; changes under
  `guest/` also build in Fedora containers (`canary.yml`).
- **Try it:** `scripts/bundle.sh`, then `open dist/Gnomac.app`. Use your own machine name
  (`GNOMAC_MACHINE=gnomac-dev dist/Gnomac.app/Contents/MacOS/Gnomac setup`) so you don't touch a machine you use, and
  `GNOMAC_SUPPORT_DIR=<folder>` for settings apart from yours. `GNOMAC_DESKTOP=kde` picks KDE Plasma.
- **End to end:** `scripts/e2e.sh <machine>` **deletes that machine first**, then provisions it from zero and checks
  GPU, sound, polkit, keyring, network, Flathub, updates and more (`GNOMAC_DESKTOP=kde` for KDE Plasma). Paste its summary into
  the PR if you change `guest/`. `scripts/e2e-upgrade.sh` and `scripts/e2e-app.sh` cover upgrades and the running app:
  see [docs/e2e.md](docs/e2e.md).
- **Setup steps** live in `guest/steps.sh` as `check_<id>`/`apply_<id>` pairs and are listed in `src/provision.rs`.
  A step must be idempotent: `check` is true after `apply`, and a rerun changes nothing. Existing
  machines rerun a step whenever its code, the helpers and variables it uses, or its files change.
- **Looking inside a machine:** use `Orb::peek`, never `Orb::script`, unless the user asked for something that may start it:
  `orbctl run` boots a stopped machine.
- **What differs between desktops** goes into a method of `provision::Desktop`, not into an `if` at the call site.
- Keep the app native (objc2 + AppKit) and dependency-light.
- By contributing you agree your contribution is licensed under GPL-2.0-or-later.
