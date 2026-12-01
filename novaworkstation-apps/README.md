# novaworkstation-apps — the Nova Workstation system apps

Three small Rust apps (GTK4/libadwaita, GPLv3) that ship in every Nova Workstation
image, built from source by `build/45-novaworkstation-apps.sh`:

| App (binary) | App ID | What it does |
|---|---|---|
| `novaworkstation-setup` | `org.novaworkstation.Setup` | First-boot welcome: optional codec / gaming / dev packages |
| `novaworkstation-updates` | `org.novaworkstation.Updates` | System updates + desktop switching |
| `novaworkstation-snapshots` | `org.novaworkstation.Snapshots` | btrfs snapshots via snapper: create, restore, delete, protect from auto-cleanup |

Shared logic lives in `crates/novaworkstation-common/` (privileged commands via
pkexec, `snapper list` parsing, os-release, Italian dates,
done-flags) — no GUI code, unit-tested with plain `cargo test`.

Each app crate splits the same way: the testable logic is a library
(`src/lib.rs` exposes `steps` / `checks` / `rows`), the GTK UI is the
binary in `src/main.rs`. The split exists because on the build VM the UI
can only be type-checked (no real GTK libraries for linking): the logic
tests run with `cargo test --lib`, without GTK.

## Verify (on the VM)

```sh
export PATH="$HOME/.rust-standalone/bin:$PATH"
export PKG_CONFIG_PATH="$HOME/tmp/fake-pkgconfig"   # GTK .pc stubs, type-check only
cargo test --workspace --lib --offline              # 66 tests
rustfmt --edition 2024 --check crates/*/src/*.rs
cargo check --workspace --offline
cargo-clippy clippy --workspace --offline --all-targets -- -D warnings
```

(`cargo fmt` does not work with this standalone toolchain — use `rustfmt`
directly; `cargo clippy` needs the `cargo-clippy` binary directly.)

## Honest limits

- The UIs are only type-checked here, never executed or seen; the real
  first run is on Fedora (laptop / first-boot VM test).
- Details per app in `crates/novaworkstation-*/README.md`.
