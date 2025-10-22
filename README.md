# CMA — Clear My Arch (v0.2)

A TUI for Arch Linux to browse installed packages and mark them for uninstall.

## What’s new in v0.2
- Selected row is highlighted with **background** and **auto-scrolls** to stay in view.
- The **filter bar** lives at the top of the left panel:
  `installed: 129 [s]elected: 1 [f]ilter: <query>`
  - **`s`** toggles “show only marked”.
  - **`f`** focuses the filter; typing updates the list live.
- **Source trait** abstraction with a `pacman` backend; `libalpm` backend scaffold (feature-gated).
- No heavy global graph build; reasons computed from each package’s `Required By` list and the pacman preview set.

## Build & Run

```bash
cargo build --release
./target/release/cma           # browse + preview
sudo -E ./target/release/cma   # actually remove
```

## Keys

- Arrow keys, PgUp/PgDn, g/G — navigate
- **s** — toggle show only selected
- **f** — focus filter (type to update; Enter/Esc to finish)
- **Space** — mark/unmark
- **Enter** — confirm & run removal (uses pacman -R …)
- **q** — quit
