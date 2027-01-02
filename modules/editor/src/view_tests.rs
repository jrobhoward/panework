#![allow(non_snake_case)]

use std::path::Path;

use panework::egui::{
    CentralPanel, Context, FontDefinitions, Frame, FullOutput, MouseWheelSource, MouseWheelUnit,
    OutputCommand, PointerButton, RawInput, Shape, TouchPhase,
};
use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::text::Indent;

/// Size of the window, in points.
const SIZE: Vec2 = vec2(600.0, 300.0);
const INDENT: Indent = Indent {
    width: 4,
    with_tabs: false,
};

/// A view in a window of its own, without a module.
struct Window {
    ctx: Context,
    view: View,
    text: Text,
    /// `None` for the usual keys.
    vim: Option<Vim>,
    register: Register,
    syntax: Syntax,
    font: FontId,
    grid: Grid,
    time: f64,
    modifiers: Modifiers,
    output: FullOutput,
}

impl Window {
    fn new(text: &str) -> Self {
        let ctx = Context::default();
        ctx.set_fonts(FontDefinitions::default());
        let mut window = Self {
            ctx,
            view: View::default(),
            text: Text::new(text, INDENT),
            vim: None,
            register: Register::default(),
            syntax: Syntax::default(),
            font: FontId::monospace(13.0),
            grid: Grid {
                width: 0.0,
                height: 0.0,
            },
            time: 0.0,
            modifiers: Modifiers::NONE,
            output: FullOutput::default(),
        };
        window.measure();
        window.view.focus();
        window.frames(3);
        window
    }

    fn frame(&mut self, mut events: Vec<Event>) {
        self.time += 0.05;
        events.insert(0, Event::ModifiersChanged(self.modifiers));
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            time: Some(self.time),
            events,
            ..RawInput::default()
        };
        let Self {
            ctx,
            view,
            text,
            vim,
            register,
            syntax,
            font,
            ..
        } = self;
        self.output = ctx.run_ui(input, |ui| {
            CentralPanel::default().frame(Frame::NONE).show(ui, |ui| {
                let keys = match vim {
                    Some(vim) => Keys::Vim(vim, register),
                    None => Keys::Usual,
                };
                view.show(ui, text, Look { font, marked: None }, keys, syntax);
            });
        });
        self.output.textures_delta.clear();
    }

    fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.frame(Vec::new());
        }
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.modifiers = modifiers;
        let event = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        self.frame(vec![event(true), event(false)]);
        self.modifiers = Modifiers::NONE;
        self.frames(1);
    }

    fn button(&mut self, place: Pos2, pressed: bool) {
        let modifiers = self.modifiers;
        let button = PointerButton::Primary;
        self.frame(vec![
            Event::PointerMoved(place),
            Event::PointerButton {
                pos: place,
                button,
                pressed,
                modifiers,
            },
        ]);
    }

    fn click(&mut self, place: Pos2) {
        self.button(place, true);
        self.button(place, false);
    }

    /// The middle of a character, by line and column from 0.
    fn place(&self, line: usize, column: usize) -> Pos2 {
        let grid = self.grid;
        let digits = self.text.buffer().lines().len().to_string().len().max(3) + 2;
        let origin = pos2(grid.x(digits), 0.0) - self.view.offset;
        origin
            + vec2(
                grid.x(column) + grid.width / 2.0 - 1.0,
                grid.y(line) + grid.height / 2.0,
            )
    }

    /// In a frame without the view, which would lose the focus if this came later.
    fn measure(&mut self) {
        let mut grid = None;
        let mut output = self.ctx.run_ui(RawInput::default(), |ui| {
            grid = Some(Grid::new(ui, &self.font));
        });
        output.textures_delta.clear();
        self.grid = grid.unwrap();
    }

    /// What was painted, with its place.
    fn painted(&self) -> Vec<(String, Pos2)> {
        let shapes = self.output.shapes.iter();
        let texts = shapes.filter_map(|clipped| match &clipped.shape {
            Shape::Text(text) if clipped.clip_rect.intersects(text.visual_bounding_rect()) => {
                Some((text.galley.text().to_owned(), text.pos))
            }
            _ => None,
        });
        texts.collect()
    }

    fn shows(&self, text: &str) -> bool {
        self.painted().iter().any(|(painted, _)| painted == text)
    }

    fn copied(&self) -> Option<String> {
        let commands = self.output.platform_output.commands.iter();
        let mut copied = commands.filter_map(|command| match command {
            OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        });
        copied.next()
    }

    fn cursor(&self) -> (usize, usize) {
        let Pos { line, byte } = self.text.cursor();
        (line, byte)
    }
}

/// So many lines, each with its number from 1.
fn lines(count: usize) -> String {
    let lines: Vec<String> = (1..=count).map(|line| format!("line {line}")).collect();
    lines.join("\n")
}

#[test]
fn grid____long_line____characters_are_where_the_columns_are() {
    let text = "a1_".repeat(60);
    let window = Window::new(&text);
    let grid = window.grid;

    let painter = window.ctx.debug_painter();
    let galley = layout(&painter, [(text.as_str(), Color32::WHITE)], &window.font);

    let glyphs = galley.rows[0].glyphs.iter().enumerate();
    for (column, glyph) in glyphs {
        let distance = (glyph.pos.x - grid.x(column)).abs();
        assert!(distance < 1.0, "{column}: {distance}");
    }
}

#[test]
fn show____many_lines____draws_only_those_that_can_be_seen() {
    let mut window = Window::new(&lines(100_000));

    assert!(window.shows("line 1") && window.shows("1"));
    assert!(window.painted().len() < 100);
    window.key(Key::End, Modifiers::COMMAND);

    assert!(window.shows("line 100000") && window.shows("100000"));
    assert!(!window.shows("line 1"));
    assert!(window.painted().len() < 100);
}

#[test]
fn show____very_long_line____draws_only_the_part_that_can_be_seen() {
    let mut window = Window::new(&"abcdefghij".repeat(100_000));

    window.key(Key::End, Modifiers::NONE);

    let painted = window.painted();
    let longest = painted.iter().map(|(text, _)| text.len()).max().unwrap();
    assert!((20..MAX_COLUMNS).contains(&longest), "{longest}");
    assert!(painted.iter().any(|(text, _)| text.ends_with("hij")));
}

#[test]
fn type____at_the_end_of_the_window____follows_the_cursor() {
    let mut window = Window::new(&lines(200));

    for _ in 0..50 {
        window.key(Key::ArrowDown, Modifiers::NONE);
    }
    window.frame(vec![Event::Text("x".to_owned())]);

    assert!(window.shows("xline 51"));
    assert!(!window.shows("line 1"));
}

#[test]
fn page____down_and_up____turns_the_text_as_far_as_the_cursor() {
    let mut window = Window::new(&lines(200));
    let page = window.view.page(window.grid);

    window.key(Key::PageDown, Modifiers::NONE);
    assert_eq!(window.cursor(), (page - 1, 0));
    // The last line of before is the first one now.
    assert!(
        window
            .painted()
            .iter()
            .any(|(text, place)| { *text == format!("line {page}") && place.y.abs() < 1.0 })
    );
    window.key(Key::PageUp, Modifiers::NONE);

    assert_eq!(window.cursor(), (0, 0));
    assert_eq!(window.view.offset, Vec2::ZERO);
}

#[test]
fn mouse____click_and_drag____selects() {
    let mut window = Window::new("one two\nthree four\nfive");

    let (from, to) = (window.place(0, 4), window.place(1, 5));
    window.click(from);
    assert_eq!(window.cursor(), (0, 4));
    // Later, so that it is no double click.
    window.time += 2.0;
    window.button(from, true);
    window.frame(vec![Event::PointerMoved(to)]);
    window.button(to, false);

    assert_eq!(window.text.selected_text(), "two\nthree");
}

#[rstest]
#[case::word(2, "three")]
#[case::line(3, "two three\n")]
fn mouse____several_clicks____select_more(#[case] clicks: usize, #[case] expected: &str) {
    let mut window = Window::new("one\ntwo three\nfour");
    let place = window.place(1, 5);

    for _ in 0..clicks {
        window.click(place);
    }

    assert_eq!(window.text.selected_text(), expected);
}

#[test]
fn mouse____click_with_shift____extends_the_selection() {
    let mut window = Window::new("one two");
    let (first, second) = (window.place(0, 1), window.place(0, 5));

    window.click(first);
    window.time += 2.0;
    window.modifiers = Modifiers::SHIFT;
    window.click(second);

    assert_eq!(window.text.selected_text(), "ne t");
}

#[test]
fn line_numbers____dragged____select_whole_lines() {
    let mut window = Window::new("a\nb\nc\nd");
    let at = |line| pos2(5.0, window.place(line, 0).y);
    let (first, second, third) = (at(0), at(1), at(2));

    window.button(second, true);
    assert_eq!(window.text.selected_text(), "b\n");
    window.frame(vec![Event::PointerMoved(third)]);
    assert_eq!(window.text.selected_text(), "b\nc\n");
    window.frame(vec![Event::PointerMoved(first)]);
    window.button(first, false);

    assert_eq!(window.text.selected_text(), "a\nb\n");
}

#[test]
fn touch____dragged____scrolls_and_selects_nothing() {
    use panework::egui::{TouchDeviceId, TouchId};
    let mut window = Window::new(&lines(200));
    let touch = |phase, place| {
        vec![Event::Touch {
            device_id: TouchDeviceId(1),
            id: TouchId(1),
            phase,
            pos: place,
            force: None,
        }]
    };
    let from = pos2(200.0, 250.0);

    let mut events = touch(TouchPhase::Start, from);
    window.frame(events);
    window.button(from, true);
    for step in 1_u8..10 {
        let place = from - vec2(0.0, 20.0 * f32::from(step));
        events = touch(TouchPhase::Move, place);
        events.push(Event::PointerMoved(place));
        window.frame(events);
    }

    assert!(window.view.offset.y > 50.0, "{:?}", window.view.offset);
    assert!(window.text.selection().is_empty());
}

#[test]
fn wheel____turned____scrolls_without_the_cursor() {
    let mut window = Window::new(&lines(200));
    let place = window.place(3, 3);

    window.frame(vec![
        Event::PointerMoved(place),
        Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, -300.0),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        },
    ]);
    window.frames(20);

    assert!(window.view.offset.y > 100.0, "{:?}", window.view.offset);
    assert_eq!(window.cursor(), (0, 0));
}

#[test]
fn colours____name_of_the_file____decides_which_are_painted() {
    let mut window = Window::new("let a = 1;");
    let colors = |window: &Window| -> Vec<(String, Color32)> {
        let texts = window.output.shapes.iter().filter_map(|clipped| {
            let Shape::Text(text) = &clipped.shape else {
                return None;
            };
            let job = &text.galley.job;
            let parts = job.sections.iter().map(|section| {
                let Range { start, end } = section.byte_range;
                (job.text[start.0..end.0].to_owned(), section.format.color)
            });
            job.text.starts_with("let").then(|| parts.collect())
        });
        texts.flat_map(|parts: Vec<_>| parts).collect()
    };
    let visuals = window.ctx.global_style().visuals.clone();
    let usual = syntax::usual(&visuals);
    assert_eq!(colors(&window), [("let a = 1;".to_owned(), usual)]);

    window.syntax.set_path(Some(Path::new("a.rs")));
    window.frames(1);

    let expected = [
        ("let", Token::Keyword.color(&visuals)),
        (" a = ", usual),
        ("1", Token::Value.color(&visuals)),
        (";", usual),
    ];
    assert_eq!(
        colors(&window),
        expected.map(|(text, color)| (text.to_owned(), color))
    );
}

/// Distances between the lines of [`lines`] and their numbers.
fn distances(window: &Window) -> Vec<f32> {
    let painted = window.painted();
    let numbered = painted.iter().filter_map(|(text, place)| {
        let number = text.strip_prefix("line ")?;
        let (_, beside) = painted.iter().find(|(text, _)| text == number)?;
        Some((place.y - beside.y).abs())
    });
    numbered.collect()
}

#[test]
fn line_numbers____after_a_jump_to_long_lines____are_beside_their_lines() {
    // The scroll bar at the bottom comes with the long line.
    let long = "long ".repeat(50);
    let mut window = Window::new(&format!("{}\n{long}\nline 202", lines(200)));
    let end = window.text.buffer().end();

    window.text.set_cursor(end);
    window.view.reveal();

    for _ in 0..10 {
        window.frames(1);
        let distances = distances(&window);
        assert!(distances.len() > 10);
        assert!(
            distances.iter().all(|distance| *distance < 0.1),
            "{distances:?}"
        );
    }
}

#[test]
fn line_numbers____while_scrolling____are_beside_their_lines() {
    let mut window = Window::new(&lines(200));
    let place = window.place(3, 3);

    window.frame(vec![
        Event::PointerMoved(place),
        Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, -300.0),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        },
    ]);

    for _ in 0..10 {
        window.frames(1);
        let distances = distances(&window);
        assert!(distances.len() > 10);
        assert!(
            distances.iter().all(|distance| *distance < 0.1),
            "{distances:?}"
        );
    }
}

#[test]
fn clipboard____cut_and_paste____moves_the_text() {
    let mut window = Window::new("one two");

    window.key(Key::ArrowRight, Modifiers::SHIFT | Modifiers::CTRL);
    window.frame(vec![Event::Copy]);
    assert_eq!(window.copied().as_deref(), Some("one"));
    window.frame(vec![Event::Cut]);
    assert_eq!(window.copied().as_deref(), Some("one"));
    window.key(Key::End, Modifiers::NONE);
    window.frame(vec![Event::Paste("a\r\nb".to_owned())]);

    assert_eq!(window.text.buffer().text(), " twoa\nb");
}

#[test]
fn input_method____writes____text_changes_when_it_is_done() {
    let mut window = Window::new("ab");
    window.key(Key::ArrowRight, Modifiers::NONE);
    let preedit = |text: &str| {
        vec![Event::Ime(ImeEvent::Preedit {
            text: text.to_owned(),
            active_range_chars: None,
        })]
    };

    window.frame(preedit("nih"));
    assert!(window.shows("nih"));
    assert_eq!(window.text.buffer().text(), "ab");
    assert!(window.output.platform_output.ime.is_some());
    window.frame(vec![Event::Ime(ImeEvent::Commit("日".to_owned()))]);

    assert!(!window.shows("nih"));
    assert_eq!(window.text.buffer().text(), "a日b");
}

#[rstest]
#[case::plain("ab c", &[(0, "ab c")])]
#[case::tabs("\ta\tb", &[(4, "a"), (8, "b")])]
#[case::wide("a日b本", &[(0, "a"), (1, "日"), (3, "b"), (4, "本")])]
#[case::one_sign("e\u{301}x", &[(0, "e\u{301}x")])]
#[case::control("a\rb", &[(0, "a·b")])]
#[case::nothing("", &[])]
fn pieces____each_line____are_where_they_belong(
    #[case] line: &str,
    #[case] expected: &[(usize, &str)],
) {
    let pieces = pieces(line, 4, 0..100, &[]);

    let pieces: Vec<(usize, &str)> = pieces
        .iter()
        .map(|piece| (piece.column, piece.text.as_str()))
        .collect();
    assert_eq!(pieces, expected);
}

#[test]
fn pieces____parts_with_colours____end_where_the_parts_end() {
    let parts = [(0..3, Token::Keyword), (5..9, Token::Text)];

    let pieces = pieces("let é\tab c", 4, 1..100, &parts);

    let found: Vec<_> = pieces
        .iter()
        .map(|piece| (piece.text.as_str(), piece.parts.as_slice()))
        .collect();
    let expected: [(&str, &[_]); 2] = [
        ("et é", &[(2, Some(Token::Keyword)), (5, None)]),
        ("ab c", &[(2, Some(Token::Text)), (4, None)]),
    ];
    assert_eq!(found, expected);
}

proptest! {
    #[test]
    fn pieces____any_line____are_in_order(line: String, start in 0_usize..40, count in 0_usize..40) {
        let pieces = pieces(&line, 4, start..start + count, &[]);

        prop_assert!(pieces.windows(2).all(|pair| pair[0].column < pair[1].column));
        prop_assert!(pieces.iter().all(|piece| piece.column < start + count));
    }
}

impl Window {
    fn with_vim(text: &str) -> Self {
        let mut window = Self::new(text);
        window.vim = Some(Vim::new(&mut window.text));
        window.frames(1);
        window
    }

    fn type_text(&mut self, typed: &str) {
        for sign in typed.chars() {
            self.frame(vec![Event::Text(sign.to_string())]);
        }
    }
}

#[test]
fn vim____commands____change_the_text_and_copy() {
    let mut window = Window::with_vim("one two\nthree");

    window.type_text("wyw");
    let copied = |command: &OutputCommand| *command == OutputCommand::CopyText("two".to_owned());
    assert!(window.output.platform_output.commands.iter().any(copied));
    window.type_text("P2x");

    assert_eq!(window.text.buffer().line(0), "one twwo");
    window.type_text("ix");
    window.key(Key::Escape, Modifiers::NONE);
    assert_eq!(window.text.buffer().line(0), "one twxwo");
}

#[test]
fn vim____input_method____is_only_for_insert_mode() {
    let mut window = Window::with_vim("one");
    let has_ime = |window: &Window| window.output.platform_output.ime.is_some();
    assert!(!has_ime(&window));

    window.type_text("i");

    window.frames(1);
    assert!(has_ime(&window));
}

#[test]
fn vim____click____is_on_the_character_below() {
    let mut window = Window::with_vim("one two");

    // On the right half of it, which is closer to the next one.
    let place = window.place(0, 2) + vec2(window.grid.width / 3.0, 0.0);
    window.click(place);

    assert_eq!(window.text.cursor(), Pos::new(0, 2));
}

#[test]
fn vim____pages____scroll_too() {
    let mut window = Window::with_vim(&"a\n".repeat(200));
    let page = window.view.page(window.grid);

    window.key(Key::F, Modifiers::CTRL);

    assert_eq!(window.text.cursor().line, page - 1);
    let lines = window.view.offset.y / window.grid.height;
    assert!((lines - (page - 1) as f32).abs() < 0.01, "{lines}");
}
