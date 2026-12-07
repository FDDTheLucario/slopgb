# The window-Y trigger and the window machine

Being re-derived (docs/rederivation/ppu-window.md); the boundary entry points
are in `crates/slopgb-core/src/ppu/render/window.rs`. This file is replaced by the
derived description.

FF41 is read from the render's pipe at the one sample instant
(`Ppu::derived_stat`; [`line-start-timeline.md`](line-start-timeline.md),
"Mode-3 exit on object and window lines"). The write instants the window
ladders resolve are in `line-start-timeline.md`, "Render-register writes" and
"CGB writes".
