# Contributing to Leaf

The active editor is on **main**. Target pull requests at that branch.
The ApexDesk prototype is archived on `archive/apexdesk-main-2026-11-02`. Start with [current state](PROJECT_STATUS.md),
[architecture and code map](docs/ARCHITECTURE.md), [current roadmap](ROADMAP.md)
and [project decisions](docs/DECISIONS.md). [AGENTS.md](AGENTS.md) has the same
working constraints for automated contributors. [Continuing guide](docs/CONTINUING.md)
is available in Spanish for moving work between conversations.

## Build and check

Linux, Rust 1.95 or newer, pkg-config, GTK 4.14+ and libadwaita 1.5+ development
libraries are required. Ubuntu CI installs libgtk-4-dev/libadwaita-1-dev, Xvfb,
gettext and the other tools declared by the workflow. GNOME OS users can test
the published Flatpak without installing development packages on the host.

```sh
bash tools/prepare-language-data.sh
export CRAFT_I18N_DIR="$PWD/.build-deps/craft-i18n" CRAFT_I18N_REQUIRED=1
cargo fmt --package wordcraft-gnome -- --check
python -m unittest discover -s tools -p 'test_*.py'
python tools/update_translations.py --check --compile
python tools/check_project_docs.py
cargo test --locked
cargo build --release --locked --features gui --bin wordcraft-gnome
./target/release/wordcraft-gnome
```

After changing Rust formatting, source locations or visible strings, run
`python tools/update_translations.py --compile`, update translations when needed,
and repeat the check. It preserves the same gettext catalog/message format.
Format the Leaf package only; do not reformat or modify vendor as part of a
frontend cleanup. The installed application is Leaf; the internal Cargo target
keeps its existing wordcraft-gnome name.

With LLD installed (`ld.lld`; Rust brings it for x86-64), the optimized program keeps together the
functions that run at startup. Without it, it is linked as usual and uses more memory.

For Windows build, packaging and validation, see [the Windows guide](docs/WINDOWS.md).
Windows packages are generated occasionally rather than for every Linux alpha.

## Making a focused change

Use public WordCraft Session/layout/command APIs. Keep the engine, renderer,
locked revisions and existing compatibility patches intact for Leaf work.
Propose a reproducible engine defect upstream rather than adding a frontend
fork. Follow [UPDATING_WORDCRAFT](UPDATING_WORDCRAFT.md) for an authorized upgrade.

The GTK entry point is small; [src/gnome](src/gnome) contains private modules and
[diagnostics](src/gnome/diagnostics) contains real-widget checks. Reuse existing
adapters and weak/cancellable ownership patterns. Add a focused regression for
a real defect where useful; exercise actual GTK activation/input for interaction
changes. Documentation-only changes do not need a new executable or release.

Describe the problem, resulting behavior, tested source and material limits in
the PR. Existing full-corpus and independent Writer audits are optional when
justified, not mandatory per release. Do not convert automated success into a
claim that a person tested GNOME OS, Orca, braille or a physical printer.

## Editing workflow regressions

The accepted alpha35 workflows have focused headless coverage in
`tests/workflows_alpha35.rs`. With an X11 test display, the optimized binary can
exercise the actual native controls and gestures:

```sh
./target/release/wordcraft-gnome --workflows35-ui-test
bash tools/workflows35-pointer-test.sh ./target/release/wordcraft-gnome
```

The pointer driver needs the X11 tools installed by CI and a 2800×2200 display;
it launches a separate native GTK file source. CI repeats it in English/Spanish
and at HiDPI, then uses `tools/workflows35-installed-test.sh` for the real Flatpak
portal and relocated-prefix checks. See [workflow behavior and limits](docs/history/ALPHA35_WORKFLOWS.md).

The revised alpha36 controls add `--workflows36-ui-test`,
`tools/workflows36-pointer-test.sh` and
`tools/workflows36-template-folder-test.sh`. The installed runner executes these
alongside the alpha35 and existing mandatory regressions on both runtimes.
[Behavior and limits](docs/history/ALPHA36_INTERFACE.md).

## Reporting and translations

[Bug reports](https://github.com/frandavid100/leaf/issues/new/choose) and real
file tests are welcome in English or Spanish. Use the [testing guide](docs/TESTING.md)
and attach a minimal, invented/anonymized reproducer, never confidential files.

[PO contributions](docs/TRANSLATING.md) are available now; hosted Weblate setup
is pending the maintainer. Public screenshots are also reserved for the maintainer.
AI-assisted contributions should disclose affected parts and validation; tests
are not a substitute for understanding a change. There is no promised response
time. Lost content, saving failures and crashes take priority over appearance.
