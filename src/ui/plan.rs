//! Dynamic multi-arrangement responsive layout solver for EMILIE.
//!
//! Computes exact non-overlapping rectangles for every screen from `320×320`
//! (minimum iOS AUv3) through `1400×420` (DAW panel) up to `2800×1900`:
//! - `Way::Wide4`    — Stage + Scene Rail over all 4 group cards side-by-side
//! - `Way::Side4`    — Left Stage+Scenes, Right 4 group cards side-by-side (wide DAW strip)
//! - `Way::Grid2x2`  — Stage + Scene Rail over 2×2 group cards (portrait tablet / square)
//! - `Way::SideTabs` — Left Stage+Scenes, Right tabbed active card (landscape phone / compact desktop)
//! - `Way::StackTabs`— Stacked Stage, Scene Rail, and tabbed active card (portrait phone / tiny square)

use egui::{Rect, pos2};

/// Safe-area insets in logical points (iOS notch / home indicator, zero on desktop).
#[derive(Clone, Copy, Debug, Default)]
pub struct Insets {
    pub top: f32,
    pub left: f32,
    pub bottom: f32,
    pub right: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Wide4,
    Side4,
    Grid2x2,
    SideTabs,
    StackTabs,
}

/// Group metadata for the 4 architectural parameter cards.
#[derive(Clone, Copy, Debug)]
pub struct GroupSpec {
    pub name: &'static str,
    pub short: &'static str,
    pub count: usize,
}

pub const GROUPS: [GroupSpec; 4] = [
    GroupSpec { name: "TIME", short: "TIME", count: 8 },
    GroupSpec { name: "MATTER", short: "MATTER", count: 10 },
    GroupSpec { name: "MEMORY", short: "MEMORY", count: 8 },
    GroupSpec { name: "BODY", short: "BODY", count: 5 },
];

#[derive(Clone, Debug)]
pub struct Plan {
    pub way: Way,
    pub full: Rect,
    pub safe: Rect,
    pub header: Rect,
    pub stage: Rect,
    pub scenes: Rect,
    pub scenes_two_row: bool,
    pub tabs: Option<[Rect; 4]>,
    pub cards: [Option<Rect>; 4],
    pub scale: f32,
    pub compact: bool,
    pub gap: f32,
}

impl Plan {
    pub fn solve(full: Rect, insets: Insets, active_tab: usize) -> Self {
        let active_tab = active_tab.min(3);
        let fw = full.width().max(200.0);
        let fh = full.height().max(200.0);

        // Clamp safe insets to at most 25% of each dimension (responsive-gui.md §3)
        let pad = (fw.min(fh) * 0.015).clamp(4.0, 14.0);
        let it = insets.top.min(fh * 0.25);
        let ib = insets.bottom.min(fh * 0.25);
        let il = insets.left.min(fw * 0.25);
        let ir = insets.right.min(fw * 0.25);

        let safe = Rect::from_min_max(
            pos2(full.min.x + il + pad, full.min.y + it + pad),
            pos2(full.max.x - ir - pad, full.max.y - ib - pad),
        );
        let w = safe.width().max(180.0);
        let h = safe.height().max(180.0);

        let compact = w < 560.0 || h < 420.0;
        let gap = if compact { 6.0 } else { (w.min(h) * 0.013).clamp(8.0, 12.0) };
        let scale = (w.min(h) / 740.0).clamp(0.72, 1.35);

        let header_h = if h < 360.0 {
            28.0
        } else if compact {
            34.0
        } else {
            (h * 0.056).clamp(38.0, 48.0)
        };
        let header = Rect::from_min_max(safe.min, pos2(safe.max.x, safe.min.y + header_h));
        let body = Rect::from_min_max(pos2(safe.min.x, header.max.y + gap), safe.max);
        let bw = body.width();
        let bh = body.height();

        // Pick the arrangement that fits best without squeezing rows or clipping
        let way = if bw >= 920.0 && bh >= 520.0 {
            Way::Wide4
        } else if bw >= 1080.0 && bh >= 300.0 {
            Way::Side4
        } else if bw >= 680.0 && bh >= 660.0 {
            Way::Grid2x2
        } else if bw >= 440.0 && bw > bh * 1.12 {
            Way::SideTabs
        } else {
            Way::StackTabs
        };

        let mut tabs = None;
        let mut cards = [None; 4];
        let stage: Rect;
        let scenes: Rect;
        let scenes_two_row: bool;

        match way {
            Way::Wide4 => {
                // Spacious desktop & landscape tablet: clean sculptural stage + Scene Rail over 4 columns
                let scenes_h = (bh * 0.072).clamp(44.0, 52.0);
                // Reserve generous height for cards (Matter has 10 rows -> needs ~360..460 pt)
                let min_cards_h = (bh * 0.56).max(316.0).min(bh - scenes_h - gap * 2.0 - 110.0);
                let stage_h = (bh - min_cards_h - scenes_h - gap * 2.0).clamp(110.0, 290.0);
                let cards_h = (bh - stage_h - scenes_h - gap * 2.0).max(200.0);

                stage = Rect::from_min_max(body.min, pos2(body.max.x, body.min.y + stage_h));
                scenes = Rect::from_min_max(pos2(body.min.x, stage.max.y + gap), pos2(body.max.x, stage.max.y + gap + scenes_h));
                scenes_two_row = false;

                let cards_y0 = scenes.max.y + gap;
                let cards_y1 = (cards_y0 + cards_h).min(body.max.y);
                // Proportions: Time 1.0, Matter 1.25 (10 params -> clean 2-col or tall 1-col), Memory 1.0, Body 0.82
                let weights = [1.00f32, 1.28, 1.00, 0.82];
                let sum_w: f32 = weights.iter().sum();
                let avail_w = bw - gap * 3.0;
                let mut x = body.min.x;
                for i in 0..4 {
                    let cw = if i == 3 { body.max.x - x } else { avail_w * (weights[i] / sum_w) };
                    cards[i] = Some(Rect::from_min_max(pos2(x, cards_y0), pos2(x + cw, cards_y1)));
                    x += cw + gap;
                }
            }
            Way::Side4 => {
                // Wide short DAW strip (e.g. 1400×420): Left Stage + 2-row Scene Rail, Right 4 cards
                let left_w = (bw * 0.28).clamp(270.0, 390.0);
                let left = Rect::from_min_max(body.min, pos2(body.min.x + left_w, body.max.y));
                let right = Rect::from_min_max(pos2(left.max.x + gap, body.min.y), body.max);

                let scenes_h = 74.0f32.min(bh * 0.34);
                stage = Rect::from_min_max(left.min, pos2(left.max.x, left.max.y - scenes_h - gap));
                scenes = Rect::from_min_max(pos2(left.min.x, stage.max.y + gap), left.max);
                scenes_two_row = true;

                let weights = [1.00f32, 1.38, 1.00, 0.78];
                let sum_w: f32 = weights.iter().sum();
                let avail_w = right.width() - gap * 3.0;
                let mut x = right.min.x;
                for i in 0..4 {
                    let cw = if i == 3 { right.max.x - x } else { avail_w * (weights[i] / sum_w) };
                    cards[i] = Some(Rect::from_min_max(pos2(x, right.min.y), pos2(x + cw, right.max.y)));
                    x += cw + gap;
                }
            }
            Way::Grid2x2 => {
                // Portrait tablet (820×1180) & square (900×900): Stage + Scene Rail over 2×2 cards
                let scenes_h = (bh * 0.06).clamp(44.0, 52.0);
                let stage_h = (bh * 0.22).clamp(130.0, 260.0);
                stage = Rect::from_min_max(body.min, pos2(body.max.x, body.min.y + stage_h));
                scenes = Rect::from_min_max(pos2(body.min.x, stage.max.y + gap), pos2(body.max.x, stage.max.y + gap + scenes_h));
                scenes_two_row = bw < 560.0;

                let grid = Rect::from_min_max(pos2(body.min.x, scenes.max.y + gap), body.max);
                let cw = (grid.width() - gap) * 0.5;
                let ch = (grid.height() - gap) * 0.5;
                cards[0] = Some(Rect::from_min_max(grid.min, pos2(grid.min.x + cw, grid.min.y + ch)));
                cards[1] = Some(Rect::from_min_max(pos2(grid.min.x + cw + gap, grid.min.y), pos2(grid.max.x, grid.min.y + ch)));
                cards[2] = Some(Rect::from_min_max(pos2(grid.min.x, grid.min.y + ch + gap), pos2(grid.min.x + cw, grid.max.y)));
                cards[3] = Some(Rect::from_min_max(pos2(grid.min.x + cw + gap, grid.min.y + ch + gap), grid.max));
            }
            Way::SideTabs => {
                // Landscape phone (852×393, 812×375, 667×375) & small desktop (480×380)
                let left_w = (bw * 0.40).clamp(168.0, 340.0).min(bw - 240.0);
                let left = Rect::from_min_max(body.min, pos2(body.min.x + left_w, body.max.y));
                let right = Rect::from_min_max(pos2(left.max.x + gap, body.min.y), body.max);

                let scenes_h = if bh < 310.0 { 62.0 } else { 72.0 };
                stage = Rect::from_min_max(left.min, pos2(left.max.x, left.max.y - scenes_h - gap));
                scenes = Rect::from_min_max(pos2(left.min.x, stage.max.y + gap), left.max);
                scenes_two_row = true;

                let tab_h = if bh < 320.0 { 24.0 } else { 28.0 };
                let tw = (right.width() - gap * 3.0) * 0.25;
                let mut tab_rects = [Rect::NOTHING; 4];
                for i in 0..4 {
                    let x0 = right.min.x + i as f32 * (tw + gap);
                    let x1 = if i == 3 { right.max.x } else { x0 + tw };
                    tab_rects[i] = Rect::from_min_max(pos2(x0, right.min.y), pos2(x1, right.min.y + tab_h));
                }
                tabs = Some(tab_rects);
                let card_rect = Rect::from_min_max(pos2(right.min.x, right.min.y + tab_h + gap), right.max);
                cards[active_tab] = Some(card_rect);
            }
            Way::StackTabs => {
                // Portrait phones (393×852, 375×812, 375×667), Split View (320×1180), & tiny 320×320
                scenes_two_row = bw < 500.0;
                let scenes_h = if bh < 310.0 {
                    54.0
                } else if scenes_two_row {
                    68.0
                } else {
                    44.0
                };
                let tab_h = if bh < 310.0 { 22.0 } else { 28.0 };
                // Ensure the active card always has enough room for 10 controls (in 2 cols if tight)
                let min_card_h = if bh < 310.0 { 134.0 } else { (bh * 0.48).clamp(210.0, 420.0) };
                let avail_stage = (bh - scenes_h - tab_h - min_card_h - gap * 3.0).max(42.0);
                let stage_h = avail_stage.min((bh * 0.30).max(46.0));

                stage = Rect::from_min_max(body.min, pos2(body.max.x, body.min.y + stage_h));
                scenes = Rect::from_min_max(pos2(body.min.x, stage.max.y + gap), pos2(body.max.x, stage.max.y + gap + scenes_h));

                let tab_y0 = scenes.max.y + gap;
                let tab_y1 = tab_y0 + tab_h;
                let tw = (bw - gap * 3.0) * 0.25;
                let mut tab_rects = [Rect::NOTHING; 4];
                for i in 0..4 {
                    let x0 = body.min.x + i as f32 * (tw + gap);
                    let x1 = if i == 3 { body.max.x } else { x0 + tw };
                    tab_rects[i] = Rect::from_min_max(pos2(x0, tab_y0), pos2(x1, tab_y1));
                }
                tabs = Some(tab_rects);
                let card_rect = Rect::from_min_max(pos2(body.min.x, tab_y1 + gap), body.max);
                cards[active_tab] = Some(card_rect);
            }
        }

        Self {
            way,
            full,
            safe,
            header,
            stage,
            scenes,
            scenes_two_row,
            tabs,
            cards,
            scale,
            compact,
            gap,
        }
    }

    /// Compute the grid of parameter cell rects inside a given group card.
    /// Automatically uses 2 columns when the card is wide enough or height per
    /// row would otherwise drop below a comfortable touch/mouse floor.
    pub fn card_cells(card: Rect, count: usize, show_title: bool) -> (Option<Rect>, Vec<Rect>) {
        let pad_x = if card.width() < 220.0 { 7.0 } else { 10.0 };
        let pad_y = if card.height() < 180.0 { 5.0 } else { 8.0 };
        let title_h = if show_title {
            if card.height() < 180.0 { 16.0 } else { 22.0 }
        } else {
            0.0
        };
        let title_rect = if show_title {
            Some(Rect::from_min_max(
                pos2(card.min.x + pad_x, card.min.y + pad_y),
                pos2(card.max.x - pad_x, card.min.y + pad_y + title_h),
            ))
        } else {
            None
        };
        let inner = Rect::from_min_max(
            pos2(card.min.x + pad_x, card.min.y + pad_y + title_h + if show_title { 3.0 } else { 0.0 }),
            pos2(card.max.x - pad_x, card.max.y - pad_y),
        );

        let single_row_h = inner.height() / count.max(1) as f32;
        let use_two_cols = count >= 6 && inner.width() >= 210.0 && (single_row_h < 33.0 || (count >= 9 && inner.width() >= 270.0));

        let mut out = Vec::with_capacity(count);
        if use_two_cols {
            let cols = 2usize;
            let rows = count.div_ceil(cols);
            let col_gap = if inner.width() < 260.0 { 6.0 } else { 10.0 };
            let row_gap = if inner.height() < 150.0 { 2.0 } else { 4.0 };
            let cw = (inner.width() - col_gap) * 0.5;
            let rh = ((inner.height() - row_gap * (rows.saturating_sub(1)) as f32) / rows.max(1) as f32).max(16.0);
            for i in 0..count {
                let col = i / rows;
                let row = i % rows;
                let x0 = inner.min.x + col as f32 * (cw + col_gap);
                let y0 = inner.min.y + row as f32 * (rh + row_gap);
                out.push(Rect::from_min_max(pos2(x0, y0), pos2(x0 + cw, (y0 + rh).min(inner.max.y))));
            }
        } else {
            let row_gap = if inner.height() < 200.0 { 2.0 } else { 4.0 };
            let rh = ((inner.height() - row_gap * (count.saturating_sub(1)) as f32) / count.max(1) as f32).max(16.0);
            for i in 0..count {
                let y0 = inner.min.y + i as f32 * (rh + row_gap);
                out.push(Rect::from_min_max(pos2(inner.min.x, y0), pos2(inner.max.x, (y0 + rh).min(inner.max.y))));
            }
        }
        (title_rect, out)
    }
}
