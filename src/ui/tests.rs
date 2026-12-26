//! GUI unit tests: palette OKLCH/WCAG contrast, 18-size responsive layout fit,
//! overlay z-order click verification, scene capture sync, and quiet clock.

use super::clock::Clock;
use super::paint::{LAMP, NIGHT, PAPER, contrast_ratio};
use super::plan::{GROUPS, Insets, Plan, Way};
use super::Window;
use crate::params::{EmilieParams, EmilieParamsParamId as P, load_f32};
use egui::{Event, PointerButton, Pos2, RawInput, Rect, pos2, vec2};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use truce::prelude::Params;
use truce_core::editor::for_test_params;
use truce_egui::EditorUi;

fn contains_rect(outer: Rect, inner: Rect) -> bool {
    const EPS: f32 = 0.75;
    inner.min.x >= outer.min.x - EPS
        && inner.min.y >= outer.min.y - EPS
        && inner.max.x <= outer.max.x + EPS
        && inner.max.y <= outer.max.y + EPS
        && inner.width() > 1.0
        && inner.height() > 1.0
}

fn disjoint(a: Rect, b: Rect) -> bool {
    let inter = a.intersect(b);
    inter.width() <= 0.5 || inter.height() <= 0.5
}

#[test]
fn palette_contrast_meets_standard() {
    // Jardim Sonoro rule (`plugins.md` line 112): >= 12:1 contrast on Paper & Night
    let paper_ground = contrast_ratio(PAPER.ink, PAPER.ground);
    let paper_card = contrast_ratio(PAPER.ink, PAPER.card);
    let night_ground = contrast_ratio(NIGHT.ink, NIGHT.ground);
    let night_card = contrast_ratio(NIGHT.ink, NIGHT.card);
    let lamp_ground = contrast_ratio(LAMP.ink, LAMP.ground);
    let lamp_card = contrast_ratio(LAMP.ink, LAMP.card);

    assert!(paper_ground >= 12.0, "Paper ground contrast too low: {paper_ground:.2}");
    assert!(paper_card >= 12.0, "Paper card contrast too low: {paper_card:.2}");
    assert!(night_ground >= 12.0, "Night ground contrast too low: {night_ground:.2}");
    assert!(night_card >= 12.0, "Night card contrast too low: {night_card:.2}");
    assert!(lamp_ground >= 10.0, "Lamp ground contrast too low: {lamp_ground:.2}");
    assert!(lamp_card >= 10.0, "Lamp card contrast too low: {lamp_card:.2}");

    // Yellow fill-only chips must remain strongly legible in all 3 modes
    for (name, k) in [("Paper", PAPER), ("Lamp", LAMP), ("Night", NIGHT)] {
        let yr = contrast_ratio(k.on_yellow, k.yellow);
        assert!(yr >= 7.0, "{name} on_yellow contrast too low: {yr:.2}");
    }
}

#[test]
fn the_plan_fits_every_window() {
    let cases: [(&str, f32, f32, Insets); 18] = [
        ("default_desktop", 1180.0, 760.0, Insets::default()),
        ("large_desktop", 2800.0, 1900.0, Insets::default()),
        ("small_mac", 480.0, 380.0, Insets::default()),
        ("narrow_tall_mac", 600.0, 1000.0, Insets::default()),
        ("square_mac", 900.0, 900.0, Insets::default()),
        ("daw_strip", 1400.0, 420.0, Insets::default()),
        ("ipad_landscape", 1180.0, 820.0, Insets::default()),
        ("ipad_portrait", 820.0, 1180.0, Insets::default()),
        ("ipad_split_375", 375.0, 1180.0, Insets::default()),
        ("ipad_split_320", 320.0, 1180.0, Insets::default()),
        ("iphone_15_portrait", 393.0, 852.0, Insets { top: 59.0, left: 0.0, bottom: 34.0, right: 0.0 }),
        ("iphone_15_landscape", 852.0, 393.0, Insets { top: 0.0, left: 59.0, bottom: 21.0, right: 59.0 }),
        ("iphone_13_mini_portrait", 375.0, 812.0, Insets { top: 50.0, left: 0.0, bottom: 34.0, right: 0.0 }),
        ("iphone_13_mini_landscape", 812.0, 375.0, Insets { top: 0.0, left: 50.0, bottom: 21.0, right: 50.0 }),
        ("iphone_se_portrait", 375.0, 667.0, Insets { top: 20.0, left: 0.0, bottom: 0.0, right: 0.0 }),
        ("iphone_se_landscape", 667.0, 375.0, Insets::default()),
        ("compact_landscape", 640.0, 400.0, Insets::default()),
        ("ios_min_square", 320.0, 320.0, Insets::default()),
    ];

    let mut ways_seen = Vec::new();
    for (name, w, h, insets) in cases {
        let full = Rect::from_min_size(Pos2::ZERO, vec2(w, h));
        for tab in 0..4 {
            let plan = Plan::solve(full, insets, tab);
            if !ways_seen.contains(&plan.way) {
                ways_seen.push(plan.way);
            }
            assert!(contains_rect(full, plan.safe), "{name}: safe out of full");
            assert!(contains_rect(plan.safe, plan.header), "{name}: header out of safe");
            assert!(contains_rect(plan.safe, plan.stage), "{name}: stage out of safe");
            assert!(contains_rect(plan.safe, plan.scenes), "{name}: scenes out of safe");

            let mut regions = vec![plan.header, plan.stage, plan.scenes];
            if let Some(tabs) = plan.tabs {
                for t in tabs {
                    assert!(contains_rect(plan.safe, t), "{name}: tab out of safe");
                    regions.push(t);
                }
            }
            for (gi, maybe_card) in plan.cards.iter().enumerate() {
                if let Some(card) = maybe_card {
                    assert!(contains_rect(plan.safe, *card), "{name}: card {gi} out of safe");
                    regions.push(*card);
                    let (title, cells) = Plan::card_cells(*card, GROUPS[gi].count, plan.tabs.is_none());
                    assert_eq!(cells.len(), GROUPS[gi].count);
                    if let Some(tr) = title {
                        assert!(contains_rect(*card, tr), "{name}: card {gi} title out of card");
                    }
                    for (ci, c) in cells.iter().enumerate() {
                        assert!(contains_rect(*card, *c), "{name}: card {gi} cell {ci} out of card");
                    }
                    for i in 0..cells.len() {
                        for j in (i + 1)..cells.len() {
                            assert!(disjoint(cells[i], cells[j]), "{name}: card {gi} cells {i}&{j} overlap");
                        }
                    }
                }
            }
            for i in 0..regions.len() {
                for j in (i + 1)..regions.len() {
                    assert!(disjoint(regions[i], regions[j]), "{name}: regions {i}&{j} overlap");
                }
            }
        }
    }
    // Confirm the layout genuinely adapts across multiple geometric arrangements
    assert!(ways_seen.contains(&Way::Wide4));
    assert!(ways_seen.contains(&Way::Grid2x2));
    assert!(ways_seen.contains(&Way::SideTabs));
    assert!(ways_seen.contains(&Way::StackTabs));
}

#[test]
fn preset_drawer_buttons_answer() {
    let params = Arc::new(EmilieParams::new());
    let plugin_ctx = for_test_params(params.clone() as Arc<dyn Params>).with_params(params.clone());
    let mut win = Window::new(params.clone());
    win.lib.open = true;
    win.lib.category = 0; // Chambers (presets 0, 1, 2)

    let egui_ctx = egui::Context::default();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1180.0, 760.0));

    // Pass 1: render with drawer open so button rects are populated
    let _ = egui_ctx.run_ui(RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
        win.ui(ui, &plugin_ctx);
    });
    assert!(win.lib.open);
    assert!(win.lib.last_preset_rects.len() >= 2, "expected preset rows inside drawer");
    let (target_idx, target_rect) = win.lib.last_preset_rects[1];
    assert_ne!(target_idx, 0);
    let click_pos = target_rect.center();

    // Pass 2: press mouse down on the second preset button
    let _ = egui_ctx.run_ui(
        RawInput {
            screen_rect: Some(screen),
            events: vec![
                Event::PointerMoved(click_pos),
                Event::PointerButton {
                    pos: click_pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
            ],
            ..Default::default()
        },
        |ui| win.ui(ui, &plugin_ctx),
    );
    // Pass 3: release mouse button -> click fires on preset row (NOT swallowed by veil!)
    let _ = egui_ctx.run_ui(
        RawInput {
            screen_rect: Some(screen),
            events: vec![Event::PointerButton {
                pos: click_pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }],
            ..Default::default()
        },
        |ui| win.ui(ui, &plugin_ctx),
    );

    assert_eq!(win.lib.current, target_idx, "clicking preset row in overlay must select that preset");
    assert!(!win.lib.open, "selecting a preset must close the overlay drawer");
}

#[test]
fn scene_capture_updates_shared_bank() {
    let params = Arc::new(EmilieParams::new());
    params.set_plain(P::Trajectory.into(), 0.68); // nearest slot = C (index 2)
    params.set_plain(P::Density.into(), 0.87);
    params.set_plain(P::Matter.into(), 0.91);

    let before_ver = params.ui.scenes_version.load(Ordering::Acquire);
    let mut rail = super::scenes::SceneRailState::default();
    let slot = rail.capture_nearest(&params);
    assert_eq!(slot, 2);

    let after_ver = params.ui.scenes_version.load(Ordering::Acquire);
    assert!(after_ver > before_ver, "Capture must bump scenes_version");
    assert!((load_f32(&params.ui.scenes[2][0]) - 0.87).abs() < 1e-3);
    assert!((load_f32(&params.ui.scenes[2][3]) - 0.91).abs() < 1e-3);
    assert!(rail.is_flashing());
}

#[test]
fn a_still_window_is_left_alone() {
    let mut clock = Clock::new();
    let ctx = egui::Context::default();
    let repaints = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let r_clone = Arc::clone(&repaints);
    ctx.set_request_repaint_callback(move |_| {
        r_clone.fetch_add(1, Ordering::Relaxed);
    });
    clock.start(ctx);
    clock.set_moving(false);
    std::thread::sleep(std::time::Duration::from_millis(160));
    assert_eq!(repaints.load(Ordering::Relaxed), 0, "still window should not trigger background repaints");
    assert!(!clock.is_moving());
}

#[test]
fn words_and_controls_render_cleanly_at_min_size() {
    let params = Arc::new(EmilieParams::new());
    let plugin_ctx = for_test_params(params.clone() as Arc<dyn Params>).with_params(params.clone());
    let mut win = Window::new(params);
    let egui_ctx = egui::Context::default();
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(320.0, 320.0));
    for tab in 0..4 {
        win.active_tab = tab;
        let out = egui_ctx.run_ui(RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
            win.ui(ui, &plugin_ctx);
        });
        assert!(!out.shapes.is_empty());
    }
}
