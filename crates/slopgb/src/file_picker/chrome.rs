// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The picker's bands around the panes: title, navigation (buttons plus the
//! breadcrumbs or the editable path), the toolbar, the field band (save name
//! / open / select folder + cancel, or an open prompt's answer), the status
//! line and the key hints. Each draws its band and registers its click
//! targets.

use slopfp::{Crumb, Focus, Key, Mode, PromptView, View};

use super::layout::{fit, fit_tail};
use super::{Hit, Hits};
use crate::ui::Theme;
use crate::ui::canvas::{Canvas, Rect};
use crate::ui::text::{draw_text, line_height, measure};

/// Horizontal padding inside a button / text box.
const BTN_PAD: i32 = 5;
const SEP: &str = " > ";

/// One clickable button.
struct Button {
    label: &'static str,
    hit: Hit,
    pressed: bool,
    enabled: bool,
}

impl Button {
    fn new(label: &'static str, hit: Hit) -> Self {
        Self {
            label,
            hit,
            pressed: false,
            enabled: true,
        }
    }

    /// A toolbar button feeding `key` with the listing focused.
    fn tool(label: &'static str, key: Key) -> Self {
        Self::new(label, Hit::Tool(key))
    }

    fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }

    fn pressed(mut self, on: bool) -> Self {
        self.pressed = on;
        self
    }
}

fn button_w(label: &str) -> i32 {
    measure(label) + 2 * BTN_PAD
}

/// Text y that centres one line in `r`.
fn text_y(r: Rect) -> i32 {
    r.y + (r.h - line_height()) / 2
}

/// Draw `b` at `x` filling `band`'s height; returns its rect. A pressed
/// (toggled-on) button is filled with the selection colour.
fn draw_button(c: &mut Canvas, x: i32, band: Rect, b: &Button, theme: &Theme) -> Rect {
    let r = Rect::new(x, band.y, button_w(b.label), band.h);
    let (fill, fg) = match (b.pressed, b.enabled) {
        (true, _) => (theme.selection_bg, theme.selection_fg),
        (false, true) => (theme.button_face, theme.text),
        (false, false) => (theme.button_face, theme.disabled_text),
    };
    c.fill_rect(r, fill);
    theme.frame(c, r, theme.border);
    draw_text(c, r.x + BTN_PAD, text_y(r), b.label, fg);
    r
}

/// Lay `buttons` left to right from `x`, stopping before one would pass
/// `limit`; enabled ones register their hit. Returns the x after the last.
fn button_row(
    c: &mut Canvas,
    band: Rect,
    x: i32,
    limit: i32,
    buttons: &[Button],
    theme: &Theme,
    hits: &mut Hits,
) -> i32 {
    let mut x = x;
    for b in buttons {
        if x + button_w(b.label) > limit {
            break;
        }
        let r = draw_button(c, x, band, b, theme);
        if b.enabled {
            hits.push((r, b.hit.clone()));
        }
        x = r.right() + 3;
    }
    x
}

/// A recessed one-line text box; a focused one gets the accent frame and a
/// `_` cursor. Long text keeps its end visible.
fn text_box(c: &mut Canvas, r: Rect, text: &str, focused: bool, theme: &Theme) {
    c.fill_rect(r, theme.panel);
    theme.frame(c, r, if focused { theme.accent } else { theme.border });
    let shown = if focused {
        format!("{text}_")
    } else {
        text.to_string()
    };
    let shown = fit_tail(&shown, r.w - 6);
    draw_text(c, r.x + 3, text_y(r), &shown, theme.text);
}

pub(super) fn title(c: &mut Canvas, band: Rect, v: &View, theme: &Theme) {
    draw_text(c, band.x, band.y, &fit(&v.title, band.w), theme.text);
}

/// Back / forward / up / reload, then the breadcrumbs — or, while the path
/// bar has focus, the editable path. A click on the crumb area's blank part
/// starts editing the path.
pub(super) fn nav(c: &mut Canvas, band: Rect, v: &View, theme: &Theme, hits: &mut Hits) {
    let buttons = [
        Button::tool("<", Key::HistoryBack).enabled(v.can_back),
        Button::tool(">", Key::HistoryForward).enabled(v.can_forward),
        Button::tool("^", Key::Parent).enabled(v.can_parent),
        Button::tool("Reload", Key::Refresh),
    ];
    let x = button_row(c, band, band.x, band.right(), &buttons, theme, hits);
    let field = Rect::new(x + 2, band.y, (band.right() - x - 2).max(0), band.h);
    if v.path_focused {
        text_box(c, field, &v.path_bar, true, theme);
    } else {
        crumbs(c, field, &v.crumbs, theme, hits);
    }
    hits.push((field, Hit::Focus(Focus::PathBar)));
}

/// How many leading crumbs to drop so the rest fit in `avail` px (the
/// current folder always stays; a cut is shown as a leading `..`).
pub(super) fn crumbs_from(crumbs: &[Crumb], avail: i32) -> usize {
    let mut first = crumbs.len().saturating_sub(1);
    let mut total = crumbs.last().map_or(0, |c| measure(&c.label));
    while first > 0 {
        let add = measure(&crumbs[first - 1].label) + measure(SEP);
        let ellipsis = if first > 1 {
            measure("..") + measure(SEP)
        } else {
            0
        };
        if total + add + ellipsis > avail {
            break;
        }
        total += add;
        first -= 1;
    }
    first
}

fn crumbs(c: &mut Canvas, r: Rect, crumbs: &[Crumb], theme: &Theme, hits: &mut Hits) {
    c.fill_rect(r, theme.panel);
    theme.frame(c, r, theme.border);
    let first = crumbs_from(crumbs, r.w - 6);
    let y = text_y(r);
    let mut x = r.x + 3;
    if first > 0 {
        x = draw_text(c, x, y, "..", theme.hilight);
        x = draw_text(c, x, y, SEP, theme.hilight);
    }
    for (i, crumb) in crumbs.iter().enumerate().skip(first) {
        if i > first {
            x = draw_text(c, x, y, SEP, theme.hilight);
        }
        let current = i + 1 == crumbs.len();
        let x0 = x;
        let label = fit(&crumb.label, r.right() - 3 - x);
        x = draw_text(
            c,
            x,
            y,
            &label,
            if current { theme.text } else { theme.accent },
        );
        if !current {
            hits.push((
                Rect::new(x0, r.y, x - x0, r.h),
                Hit::Crumb(crumb.path.clone()),
            ));
        }
    }
}

/// File operations, bookmark, and the view toggles (lit when on).
pub(super) fn toolbar(
    c: &mut Canvas,
    band: Rect,
    v: &View,
    tree_on: bool,
    theme: &Theme,
    hits: &mut Hits,
) {
    let any = v.total > 0;
    let mut buttons = vec![
        Button::tool("New folder", Key::NewFolder),
        Button::tool("Rename", Key::Rename).enabled(any),
        Button::tool("Delete", Key::Delete).enabled(any),
        Button::tool("Copy", Key::Copy).enabled(any),
        Button::tool("Cut", Key::Cut).enabled(any),
        Button::tool("Paste", Key::Paste).enabled(v.can_paste),
        Button::tool("Bookmark", Key::Bookmark).pressed(v.bookmarked),
        Button::tool("Tree", Key::ToggleTree).pressed(tree_on),
        Button::tool("Hidden", Key::ToggleHidden).pressed(v.show_hidden),
    ];
    if !v.filters.is_empty() {
        buttons.push(Button::tool("All files", Key::ToggleAllFiles).pressed(v.all_files));
    }
    button_row(c, band, band.x, band.right(), &buttons, theme, hits);
}

/// The answer row: an open prompt's name box + yes/no, else the save name
/// (Save) or the active file filter, then the accept button and Cancel.
pub(super) fn field(
    c: &mut Canvas,
    band: Rect,
    v: &View,
    mode: Mode,
    theme: &Theme,
    hits: &mut Hits,
) {
    if let Some(p) = &v.prompt {
        prompt(c, band, p, theme, hits);
        return;
    }
    let accept = match mode {
        Mode::Open => "Open",
        Mode::Save => "Save",
        Mode::Directory => "Select this folder",
    };
    let buttons = [
        Button::new(accept, Hit::Accept),
        Button::new("Cancel", Hit::Close),
    ];
    let right = band.right() - button_w(accept) - button_w("Cancel") - 3;
    button_row(c, band, right, band.right() + 1, &buttons, theme, hits);
    let y = text_y(band);
    match (mode, &v.save_name) {
        (Mode::Save, Some(name)) => {
            let (label, color) = if v.overwrite_pending {
                ("Overwrite? Enter again:", theme.breakpoint)
            } else {
                ("Save as:", theme.text)
            };
            let x = draw_text(c, band.x, y, label, color) + 4;
            let r = Rect::new(x, band.y, (right - 4 - x).max(0), band.h);
            text_box(c, r, name, v.focus == Focus::SaveName, theme);
            hits.push((r, Hit::Focus(Focus::SaveName)));
        }
        _ if !v.filters.is_empty() => {
            let shown = if v.all_files {
                "Files: all".to_string()
            } else {
                let exts: Vec<String> = v.filters.iter().map(|e| format!("*.{e}")).collect();
                format!("Files: {}", exts.join(" "))
            };
            draw_text(
                c,
                band.x,
                y,
                &fit(&shown, right - 4 - band.x),
                theme.hilight,
            );
        }
        _ => {}
    }
}

/// An open prompt's answer row: the name box (name prompts) and OK/Cancel,
/// Yes/No for a confirmation, or the permanent delete's button, answer box
/// and Cancel. Its question shows on the status line.
fn prompt(c: &mut Canvas, band: Rect, p: &PromptView, theme: &Theme, hits: &mut Hits) {
    if p.danger {
        // The irreversible answer is Enter with the word typed into the
        // box, and its button sits at the far left, away from where the
        // trash prompt's Yes was, so a double-click on Yes lands on Cancel
        // instead. Cancel is always drawn; Delete only where it fits clear
        // of Cancel (on a narrow band Enter is the way to confirm).
        let delete = Button::new("Delete permanently", Hit::Prompt(Key::Enter));
        let cancel = Button::new("Cancel", Hit::Prompt(Key::Cancel));
        let cancel_x = band.right() - button_w("Cancel");
        button_row(c, band, cancel_x, band.right() + 1, &[cancel], theme, hits);
        let x = button_row(c, band, band.x, cancel_x - 6, &[delete], theme, hits);
        let field = Rect::new(x, band.y, (cancel_x - 4 - x).max(0), band.h);
        text_box(c, field, p.input.as_deref().unwrap_or(""), true, theme);
        return;
    }
    let (yes, no) = if p.input.is_some() {
        ("OK", "Cancel")
    } else {
        ("Yes", "No")
    };
    let buttons = [
        Button::new(yes, Hit::Prompt(Key::Enter)),
        Button::new(no, Hit::Prompt(Key::Cancel)),
    ];
    let right = band.right() - button_w(yes) - button_w(no) - 3;
    button_row(c, band, right, band.right() + 1, &buttons, theme, hits);
    if let Some(input) = &p.input {
        text_box(
            c,
            Rect::new(band.x, band.y, (right - 4 - band.x).max(0), band.h),
            input,
            true,
            theme,
        );
    }
}

/// The status line.
pub(super) fn status(c: &mut Canvas, band: Rect, v: &View, theme: &Theme) {
    let (text, alarm) = status_line(v);
    let color = if alarm { theme.breakpoint } else { theme.text };
    draw_text(c, band.x, band.y, &fit(text, band.w), color);
}

/// The status line's text and whether it is red: an open prompt's question
/// (red when irreversible), else the picker's status (red for an error). A
/// prompt's refused answer ("enter a name") is an error while the prompt
/// stays open, so it shows until the next key.
pub(super) fn status_line(v: &View) -> (&str, bool) {
    match &v.prompt {
        Some(p) if !v.error => (&p.message, p.danger),
        _ => (&v.status, v.error),
    }
}

/// The keys that apply right now (the focused pane's, or a prompt's).
pub(super) fn hint(c: &mut Canvas, band: Rect, v: &View, theme: &Theme) {
    let text = if let Some(p) = &v.prompt {
        if p.danger {
            "type delete, then Enter = delete permanently   Esc = keep it"
        } else {
            "Enter = yes / OK   Esc = no / cancel"
        }
    } else {
        match v.focus {
            Focus::Places => "Enter open  Del remove bookmark  ^D bookmark here  Tab next pane",
            Focus::Tree => "Up/Down go  Left/Right fold  Enter fold  Tab next pane  ^T hide tree",
            Focus::PathBar => "Tab complete  Enter go  Esc or ^L back to the list",
            Focus::SaveName => "Enter save  Tab next pane  Esc back to the list",
            Focus::Browse => {
                "Tab pane  Alt+Left/Right history  Bksp up  F2 rename  Del delete  \
                 ^C ^X ^V  ^Shift+N folder  ^D bookmark  ^L path  ^H hidden  F5 reload"
            }
        }
    };
    draw_text(c, band.x, band.y, &fit(text, band.w), theme.hilight);
}
