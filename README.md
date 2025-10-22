# CMA — Clear My Arch

A terminal user interface (TUI) app for Arch Linux to browse installed packages and mark them for uninstall.  
Written in Rust using [ratatui](https://github.com/ratatui-org/ratatui).

> **Heads‑up**: this initial version uses `pacman` CLI to gather package metadata and compute live previews.
> It does **not** yet link to `libalpm`. The removal *execution* shells out to `pacman`.
> Preview uses `pacman -R --print` so no root is required to *browse* and *preview*.
> To actually remove packages you must run under `sudo` or run the program as root.

## Features

- Two‑pane layout: left = installed packages (filterable); right = details of the selected package.
- Mark with **Space** (adds to `pacman -R` target list).
- **`d`** opens a Magit‑style *transient* modal to toggle removal flags:
  - `s` = `-s` recursive deps
  - `S` = `-ss` recurse all (also remove explicit deps)
  - `c` = `-c` cascade dependents
  - `u` = `-u` only unneeded targets
  - `n` = `-n` nosave (applied to the actual run, omitted in preview)
- Live preview of what *will* be removed, computed by `pacman -R … --print --print-format %n`.
- Info pane explains **why** a package would be removed: `target` / `auto-dep` / `explicit-dep (-ss)` / `cascade` / `unneeded` / `blocked`.
- Confirmation dialog before removal.
- Optional log passthrough that suspends TUI while `pacman` runs (so sudo prompts and progress print normally).

## Build & Run

```bash
# Arch/Manjaro/EndeavourOS etc.
sudo pacman -Sy --needed base-devel
# build
cargo build --release
# run (read-only; no removal without sudo)
./target/release/cma
# or run with sudo to actually remove
sudo -E ./target/release/cma
```

> When running with sudo, CMA disables raw mode to let `sudo pacman` interact with your terminal, then returns to the TUI.

## Key bindings

- **Up/Down**, **PgUp/PgDn**, **g/G** – navigate package list
- **/** – filter (type to search; Enter to apply; Esc to cancel)
- **Space** – mark/unmark for removal
- **d** – open Remove transient (toggle flags, live preview)
- **Enter** (inside transient) – confirm & run removal
- **p** – open/close preview modal (when transient is open)
- **q** – quit (Esc closes modals first)

## Notes & caveats

- This version parses `pacman -Qi` output; it may not resolve `provides`/virtual deps fully.
- Live preview is the source of truth for what pacman will remove.
- Removal of *explicitly installed* deps requires enabling `-ss` in the transient modal.
- Cascade (`-c`) is dangerous—read the preview carefully.
