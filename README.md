# CMA — Clear My Arch (v0.4)

A clean, documented TUI for Arch Linux to browse installed packages and stage removals.

## Highlights
- Startup progress logs to **stdout** (visible before the TUI opens).
- Left panel: installed packages with **auto-scrolling** selection and subtle highlight.
- Title bar with `installed`, `[s]elected`, `[f]ilter` (live typing).
- Right panel: details for the highlighted package.
- `?` opens a Help modal; footer is short to fit small terminals.
- Real `pacman` backend: `-Qq`, `-Qi` for metadata, and `-R --print` for preview.

## Build
```bash
cargo build --release
./target/release/cma            # browse+preview (no root needed)
sudo -E ./target/release/cma    # to actually remove
```

## Keys
- ↑/↓ PgUp/PgDn g/G — navigate
- **s** — toggle "show only selected"
- **f** — focus the filter; type to update; Enter/Esc to exit
- **Space** — mark/unmark for removal
- **Enter** — confirm and run removal (suspends TUI for pacman)
- **?** — toggle help
- **q** — quit
