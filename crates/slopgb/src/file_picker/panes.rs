// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The three panes: places, the directory tree, and the listing with its
//! sortable column headers. Each is a framed, recessed box; the focused one
//! gets the accent frame and paints its highlighted row in the selection
//! colours (an unfocused pane's highlight is a muted bar).

use slopfp::{Pane, PlaceRow, SortDir, SortKey, TreeRow, View};

use super::layout::{columns, fit, header_h, inner};
use super::{Hit, Hits};
use crate::ui::Theme;
use crate::ui::canvas::{Canvas, Rect};
use crate::ui::font::GLYPH_W;
use crate::ui::text::{draw_text, line_height, measure};

const GW: i32 = GLYPH_W as i32;

/// Fill `r` as a pane and frame it; returns the text area, already clipped.
fn frame(c: &mut Canvas, r: Rect, focused: bool, theme: &Theme) -> Rect {
    c.fill_rect(r, theme.panel);
    theme.frame(c, r, if focused { theme.accent } else { theme.border });
    inner(r)
}

/// Paint row `r` as highlighted; returns the text colour to draw over it.
fn highlight(c: &mut Canvas, r: Rect, focused: bool, theme: &Theme) -> u32 {
    if focused {
        c.fill_rect(r, theme.selection_bg);
        theme.selection_fg
    } else {
        c.fill_rect(r, theme.border);
        theme.text
    }
}

/// Row `i`'s rect inside text area `area`, starting `top` px down.
fn row_rect(area: Rect, top: i32, i: usize) -> Rect {
    Rect::new(
        area.x,
        area.y + top + i as i32 * line_height(),
        area.w,
        line_height(),
    )
}

pub(super) fn places(
    c: &mut Canvas,
    r: Rect,
    pane: &Pane<PlaceRow>,
    focused: bool,
    theme: &Theme,
    hits: &mut Hits,
) {
    let area = frame(c, r, focused, theme);
    let saved = c.push_clip(area);
    for (i, row) in pane.rows.iter().enumerate() {
        let rr = row_rect(area, 0, i);
        if row.header {
            draw_text(c, rr.x + 2, rr.y, &fit(&row.label, rr.w - 4), theme.hilight);
            continue;
        }
        let fg = if pane.highlight == Some(i) {
            highlight(c, rr, focused, theme)
        } else {
            theme.text
        };
        draw_text(c, rr.x + 2 + GW, rr.y, &fit(&row.label, rr.w - 4 - GW), fg);
        hits.push((rr, Hit::Place(pane.offset + i)));
    }
    c.set_clip(saved);
    hits.push((r, Hit::Focus(slopfp::Focus::Places)));
}

/// A tree row's indent: two characters per level below the shallowest row
/// in view (so a deep window keeps its nesting visible), capped so the label
/// stays in view.
pub(super) fn indent(depth: usize, base: usize, area_w: i32) -> i32 {
    (depth.saturating_sub(base) as i32 * 2 * GW).min(area_w * 2 / 3)
}

pub(super) fn tree(
    c: &mut Canvas,
    r: Rect,
    pane: &Pane<TreeRow>,
    focused: bool,
    theme: &Theme,
    hits: &mut Hits,
) {
    let area = frame(c, r, focused, theme);
    let saved = c.push_clip(area);
    let base = pane.rows.iter().map(|r| r.depth).min().unwrap_or(0);
    for (i, row) in pane.rows.iter().enumerate() {
        let rr = row_rect(area, 0, i);
        let x = rr.x + 2 + indent(row.depth, base, rr.w);
        let (fg, dim) = if pane.highlight == Some(i) {
            let fg = highlight(c, rr, focused, theme);
            (fg, fg)
        } else {
            (theme.text, theme.hilight)
        };
        let marker = match row.expanded {
            Some(true) => "-",
            Some(false) => "+",
            None => " ",
        };
        draw_text(c, x, rr.y, marker, dim);
        draw_text(
            c,
            x + 2 * GW,
            rr.y,
            &fit(&row.label, rr.right() - x - 2 * GW),
            fg,
        );
        if row.expanded.is_some() {
            let toggle = Rect::new(x - 2, rr.y, 2 * GW, rr.h);
            hits.push((toggle, Hit::TreeToggle(pane.offset + i)));
        }
        hits.push((rr, Hit::Tree(pane.offset + i)));
    }
    c.set_clip(saved);
    hits.push((r, Hit::Focus(slopfp::Focus::Tree)));
}

/// A column header's label with the sort arrow when it is the sort column.
fn header_label(name: &str, key: SortKey, v: &View) -> String {
    match (v.sort_key == key, v.sort_dir) {
        (true, SortDir::Asc) => format!("{name} ^"),
        (true, SortDir::Desc) => format!("{name} v"),
        (false, _) => name.to_string(),
    }
}

pub(super) fn list(
    c: &mut Canvas,
    r: Rect,
    v: &View,
    focused: bool,
    theme: &Theme,
    hits: &mut Hits,
) {
    let area = frame(c, r, focused, theme);
    let saved = c.push_clip(area);
    let (name_w, size_w, date_w) = columns(area.w - 4);
    let name_x = area.x + 2;
    let size_x = name_x + name_w + if size_w > 0 { 2 * GW } else { 0 };
    let date_x = size_x + size_w + if date_w > 0 { 2 * GW } else { 0 };
    // Column headers: click to sort, again to reverse.
    let hh = header_h();
    c.fill_rect(Rect::new(area.x, area.y, area.w, hh), theme.button_face);
    c.hline(area.x, area.y + hh - 1, area.w, theme.border);
    for (x, w, name, key) in [
        (name_x, name_w, "Name", SortKey::Name),
        (size_x, size_w, "Size", SortKey::Size),
        (date_x, date_w, "Modified", SortKey::Mtime),
    ] {
        if w > 0 {
            draw_text(
                c,
                x,
                area.y + 1,
                &fit(&header_label(name, key, v), w),
                theme.text,
            );
            hits.push((Rect::new(x - GW, area.y, w + 2 * GW, hh), Hit::Sort(key)));
        }
    }
    for (i, row) in v.rows.iter().enumerate() {
        let rr = row_rect(area, hh, i);
        let fg = if v.highlight == Some(i) {
            highlight(c, rr, focused, theme)
        } else {
            theme.text
        };
        let name = if row.is_dir {
            format!("{}/", row.name)
        } else {
            row.name.clone()
        };
        draw_text(c, name_x, rr.y, &fit(&name, name_w), fg);
        if size_w > 0 {
            draw_text(c, size_x + size_w - measure(&row.size), rr.y, &row.size, fg);
        }
        if date_w > 0 {
            draw_text(c, date_x, rr.y, &row.mtime, fg);
        }
        hits.push((rr, Hit::Row(v.offset + i)));
    }
    if v.total == 0 {
        let empty = if v.all_files {
            "(empty)"
        } else {
            "(no matching files)"
        };
        draw_text(c, name_x, area.y + hh, empty, theme.disabled_text);
    }
    c.set_clip(saved);
    hits.push((r, Hit::Focus(slopfp::Focus::Browse)));
}
