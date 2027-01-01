#![allow(non_snake_case)]

use egui::{Key, Modifiers, Pos2, RawInput, ViewportId};
use proptest::prelude::*;
use rstest::rstest;

use super::*;

/// One monitor, with the scale 1.
const MONITOR: [i32; 4] = [0, 0, 1920, 1080];

/// What the system says about the window in a frame.
#[derive(Clone, Copy)]
struct Given {
    time: f64,
    size: Option<Vec2>,
    maximized: bool,
    fullscreen: bool,
}

impl Given {
    fn size(width: f32, height: f32) -> Self {
        Self {
            time: 0.0,
            size: Some(vec2(width, height)),
            maximized: false,
            fullscreen: false,
        }
    }

    fn at(self, time: f64) -> Self {
        Self { time, ..self }
    }

    fn maximized(self) -> Self {
        Self {
            maximized: true,
            ..self
        }
    }
}

/// Draws a frame. Returns whether the size has changed, and what the system was asked.
fn frame_with(
    ctx: &Context,
    window: &mut MainWindow,
    given: Given,
    events: Vec<Event>,
) -> (bool, Vec<ViewportCommand>) {
    let mut input = RawInput {
        screen_rect: given.size.map(|size| Rect::from_min_size(Pos2::ZERO, size)),
        time: Some(given.time),
        events,
        ..RawInput::default()
    };
    let viewport = input.viewports.entry(ViewportId::ROOT).or_default();
    viewport.maximized = Some(given.maximized);
    viewport.fullscreen = Some(given.fullscreen);
    let mut changed = false;
    let mut output = ctx.run_ui(input, |ui| changed = window.follow(ui.ctx()));
    let viewport = output.viewport_output.remove(&ViewportId::ROOT).unwrap();
    output.drop_without_applying_deltas();
    let mut commands = viewport.commands;
    // egui itself says which colors the title bar should have.
    commands.retain(|command| !matches!(command, ViewportCommand::SetTheme(_)));
    (changed, commands)
}

fn frame(window: &mut MainWindow, given: Given) -> Vec<ViewportCommand> {
    frame_with(&Context::default(), window, given, vec![]).1
}

fn saved(size: [f32; 2], maximized: bool, monitors: &[[i32; 4]]) -> WindowSize {
    WindowSize {
        size,
        maximized,
        monitors: monitors.to_vec(),
    }
}

/// A window that was made for `monitors`, and is now on [`MONITOR`].
fn window(size: [f32; 2], maximized: bool, monitors: &[[i32; 4]]) -> MainWindow {
    let mut window = MainWindow::new(saved(size, maximized, monitors));
    window.set_monitors(Monitors {
        all: vec![MONITOR],
        space: vec2(1920.0, 1080.0),
    });
    window
}

#[test]
fn follow____interface_is_larger____notes_the_size_in_the_systems_points() {
    let ctx = Context::default();
    ctx.set_zoom_factor(2.0);
    let mut window = window([1000.0, 700.0], false, &[MONITOR]);
    // Measured before egui knew how large the interface should be.
    frame_with(&ctx, &mut window, Given::size(1000.0, 700.0), vec![]);
    assert_eq!(window.size(), &saved([1000.0, 700.0], false, &[MONITOR]));

    let (changed, _) = frame_with(&ctx, &mut window, Given::size(600.0, 400.0), vec![]);

    assert!(changed);
    assert_eq!(window.size(), &saved([1200.0, 800.0], false, &[MONITOR]));
    let (changed, _) = frame_with(&ctx, &mut window, Given::size(600.0, 400.0), vec![]);
    assert!(!changed);
}

#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "egui does not learn there that a window is maximized"
)]
fn follow____maximized____keeps_the_size_from_before() {
    let mut window = window([1000.0, 700.0], false, &[MONITOR]);
    frame(&mut window, Given::size(1100.0, 800.0));

    frame(&mut window, Given::size(1920.0, 1052.0).maximized());

    assert_eq!(window.size(), &saved([1100.0, 800.0], true, &[MONITOR]));
}

#[rstest]
#[case::fullscreen(Given { fullscreen: true, ..Given::size(1920.0, 1080.0) })]
#[case::minimized_on_windows(Given { size: None, ..Given::size(0.0, 0.0) })]
fn follow____no_size_of_its_own____keeps_everything(#[case] given: Given) {
    let mut window = window([1000.0, 700.0], false, &[MONITOR]);

    let commands = frame(&mut window, given);

    assert_eq!(commands, []);
    assert_eq!(window.size(), &saved([1000.0, 700.0], false, &[MONITOR]));
}

#[test]
fn follow____system_did_not_maximize____asks_once() {
    let mut window = window([1000.0, 700.0], true, &[MONITOR]);

    let commands = frame(&mut window, Given::size(1000.0, 700.0));

    assert_eq!(commands, [ViewportCommand::Maximized(true)]);
    // If the shell ended now, it would be maximized the next time.
    assert_eq!(window.size(), &saved([1000.0, 700.0], true, &[MONITOR]));
    assert_eq!(frame(&mut window, Given::size(1000.0, 700.0)), []);
    assert_eq!(window.size(), &saved([1000.0, 700.0], false, &[MONITOR]));
}

#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "egui does not learn there that a window is maximized"
)]
fn follow____is_maximized____asks_nothing() {
    let mut window = window([1000.0, 700.0], true, &[MONITOR]);

    let commands = frame(&mut window, Given::size(1920.0, 1052.0).maximized());

    assert_eq!(commands, []);
}

#[rstest]
#[case::same_monitors(&[MONITOR], [3800.0, 1000.0], None)]
#[case::other_monitors(&[MONITOR, [1920, 0, 1920, 1080]], [3800.0, 1000.0], Some([1728.0, 972.0]))]
#[case::other_monitors_but_it_fits(&[MONITOR, [1920, 0, 1920, 1080]], [1700.0, 900.0], None)]
#[case::first_start(&[], [1024.0, 700.0], None)]
fn follow____after_the_start____fits_the_window_to_other_monitors(
    #[case] made_for: &[[i32; 4]],
    #[case] size: [f32; 2],
    #[case] asked: Option<[f32; 2]>,
) {
    let mut window = window(size, false, made_for);

    let commands = frame(&mut window, Given::size(size[0], size[1]));

    let asked = asked.map(|size| ViewportCommand::InnerSize(size.into()));
    assert_eq!(commands, asked.into_iter().collect::<Vec<_>>());
}

#[test]
fn follow____too_large____asks_until_it_fits() {
    let mut window = window([3800.0, 1000.0], false, &[[0, 0, 3840, 2160]]);
    let fitting = [ViewportCommand::InnerSize(vec2(1728.0, 972.0))];
    let large = Given::size(3800.0, 1000.0);
    assert_eq!(frame(&mut window, large), fitting);
    assert_eq!(frame(&mut window, large.at(0.1)), fitting);
    assert_eq!(frame(&mut window, Given::size(1728.0, 972.0).at(0.2)), []);

    // From now on, the user decides.
    let commands = frame(&mut window, large.at(0.3));

    assert_eq!(commands, []);
}

#[test]
fn follow____system_refuses____gives_up() {
    let mut window = window([3800.0, 1000.0], false, &[[0, 0, 3840, 2160]]);
    let large = Given::size(3800.0, 1000.0);
    frame(&mut window, large);

    let last = frame(&mut window, large.at(SETTLING + 0.1));

    assert_eq!(last.len(), 1);
    assert_eq!(frame(&mut window, large.at(SETTLING + 0.2)), []);
}

#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "egui does not learn there that a window is maximized"
)]
fn follow____too_large_and_maximized____fits_when_it_is_not_maximized_anymore() {
    let mut window = window([3800.0, 1000.0], true, &[[0, 0, 3840, 2160]]);
    let maximized = Given::size(1920.0, 1052.0).maximized();
    assert_eq!(frame(&mut window, maximized), []);
    assert_eq!(frame(&mut window, maximized.at(60.0)), []);

    let commands = frame(&mut window, Given::size(3800.0, 1000.0).at(61.0));

    assert_eq!(commands, [ViewportCommand::InnerSize(vec2(1728.0, 972.0))]);
}

#[rstest]
#[case::soon(0.5, vec![], false)]
#[case::later(SETTLING + 0.1, vec![], true)]
#[case::pointer_moves(0.5, vec![Event::PointerMoved(Pos2::ZERO)], false)]
#[case::user_types(0.5, vec![Event::Key {
    key: Key::A,
    physical_key: None,
    pressed: true,
    repeat: false,
    modifiers: Modifiers::NONE,
}], true)]
fn is_settled____after_the_start____waits_for_the_system_or_the_user(
    #[case] time: f64,
    #[case] events: Vec<Event>,
    #[case] settled: bool,
) {
    let ctx = Context::default();
    let given = Given::size(1000.0, 700.0);
    let mut window = window([1000.0, 700.0], false, &[MONITOR]);
    frame_with(&ctx, &mut window, given, vec![]);
    assert!(!window.is_settled());

    frame_with(&ctx, &mut window, given.at(time), events);

    assert_eq!(window.is_settled(), settled);
}

/// The size that a layout wants, made for [`MONITOR`].
fn changed(now: [f32; 2], wanted: [f32; 2], maximized: bool) -> MainWindow {
    let mut window = window(now, false, &[MONITOR]);
    frame(&mut window, Given::size(now[0], now[1]));
    frame(&mut window, Given::size(now[0], now[1]).at(5.0));
    assert!(window.is_settled());
    window.change(saved(wanted, maximized, &[MONITOR]));
    window
}

#[test]
fn change____system_takes_some_frames____asks_until_the_size_is_there() {
    let mut window = changed([1000.0, 700.0], [1200.0, 800.0], false);
    let asked = [ViewportCommand::InnerSize(vec2(1200.0, 800.0))];

    let first = frame(&mut window, Given::size(1000.0, 700.0).at(6.0));
    let second = frame(&mut window, Given::size(1000.0, 700.0).at(6.1));
    let last = frame(&mut window, Given::size(1200.0, 800.0).at(6.2));

    assert_eq!(
        (first.as_slice(), second.as_slice()),
        (&asked[..], &asked[..])
    );
    assert_eq!(last, []);
    assert!(!window.is_settled());
    // From now on, the user decides.
    assert_eq!(frame(&mut window, Given::size(900.0, 600.0).at(6.3)), []);
}

#[test]
fn change____system_refuses____gives_up() {
    let mut window = changed([1000.0, 700.0], [1200.0, 800.0], false);
    let given = Given::size(1000.0, 700.0);
    frame(&mut window, given.at(6.0));

    let commands = frame(&mut window, given.at(6.1 + SETTLING));

    assert_eq!(commands, []);
    assert!(window.is_settled());
}

#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "egui does not learn there that a window is maximized"
)]
fn change____was_maximized____gets_its_size_after_that() {
    let mut window = changed([1000.0, 700.0], [1200.0, 800.0], false);
    let maximized = Given::size(1920.0, 1052.0).maximized();

    let first = frame(&mut window, maximized.at(6.0));
    let second = frame(&mut window, Given::size(1000.0, 700.0).at(6.1));

    assert_eq!(first, [ViewportCommand::Maximized(false)]);
    assert_eq!(second, [ViewportCommand::InnerSize(vec2(1200.0, 800.0))]);
}

#[test]
fn change____wants_to_be_maximized____has_the_size_for_later_first() {
    let mut window = changed([1000.0, 700.0], [1200.0, 800.0], true);

    let commands = frame(&mut window, Given::size(1000.0, 700.0).at(6.0));

    let size = ViewportCommand::InnerSize(vec2(1200.0, 800.0));
    assert_eq!(commands, [size, ViewportCommand::Maximized(true)]);
}

#[test]
fn change____made_for_larger_monitors____fits_on_these() {
    let mut window = changed([1000.0, 700.0], [1000.0, 700.0], false);
    window.change(saved([3800.0, 1000.0], false, &[[0, 0, 3840, 2160]]));

    let commands = frame(&mut window, Given::size(1000.0, 700.0).at(6.0));

    assert_eq!(commands, [ViewportCommand::InnerSize(vec2(1728.0, 972.0))]);
}

proptest! {
    #[test]
    fn apply____any_size____is_usable(size: [f32; 2], maximized: bool) {
        let size = saved(size, maximized, &[]);

        let viewport = size.apply(ViewportBuilder::default());

        let given = viewport.inner_size.unwrap();
        prop_assert!(given.min_elem() >= LIMITS.0 && given.max_elem() <= LIMITS.1);
        prop_assert_eq!(viewport.maximized, Some(maximized));
    }
}
