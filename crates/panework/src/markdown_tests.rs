#![allow(non_snake_case)]

use std::cell::RefCell;

use proptest::prelude::*;
use proptest::test_runner::TestRunner;
use pw_abi::{FrameIn, UiEvent, UiOutput, button};
use rstest::rstest;

use super::*;
use crate::egui::epaint::ClippedShape;
use crate::egui::{CentralPanel, Rect, Shape, Ui};
use crate::panel::PanelContext;

/// What notes and warnings begin with.
const NOTE: char = '•';

/// Something of each kind, in ASCII.
const ALL: &str = "# Pumps\nThe module shows the **state** of each pump, and *when* it changed. See \
    [the manual](https://example.com/manual).\n\n## Alarms\n- raised above `180` bar\n- gone below `170` bar\n  \
    - after 5 seconds\n\n1. Choose a pump\n2. Click *Acknowledge*\n\n- [x] done\n- [ ] open\n\n\
    | Tag | Limit |\n|---|---|\n| pump-1 | 180 |\n\n> A quote.\n\n```rust\nlet limit = 180.0;\n```\n\n---\n~~old~~\n\nA word[^1].\n\n[^1]: Its footnote.\n\n\
    > [!WARNING]\n> Hot.\n\n> [!NOTE]\n> Cold.\n\n> [!TIP]\n> a\n\n> [!IMPORTANT]\n> b\n\n> [!CAUTION]\n> c";

const CODE: &str = "```\nlet limit = 180.0;\n```";

fn input(events: Vec<UiEvent>) -> FrameIn {
    FrameIn {
        panel_id: "test".into(),
        size: [600.0, 2000.0],
        pixels_per_point: 1.0,
        time: 0.0,
        focused: true,
        dark_mode: true,
        modifiers: 0,
        max_texture_side: 2048,
        events,
    }
}

/// Moves the pointer there, presses and releases.
fn click(pos: [f32; 2]) -> Vec<UiEvent> {
    let button = |pressed| UiEvent::PointerButton {
        pos,
        button: button::PRIMARY,
        pressed,
        modifiers: 0,
    };
    vec![UiEvent::PointerMoved(pos), button(true), button(false)]
}

fn panel(ui: &mut Ui, texts: &[&str]) {
    CentralPanel::default().show(ui, |ui| {
        for text in texts {
            show(ui, text);
        }
    });
}

/// Draws one frame, and returns what was painted.
fn draw(context: &mut PanelContext, texts: &[&str]) -> Vec<Shape> {
    let output = context.draw(input(vec![]), |ui| panel(ui, texts));
    let shapes = output
        .shapes
        .iter()
        .map(|ClippedShape { shape, .. }| shape.clone());
    let shapes = shapes.collect();
    // Before anything can fail: egui panics if the textures are lost.
    context.convert(output);
    shapes
}

/// All that was painted as text, with its place.
fn texts(shapes: &[Shape]) -> Vec<(String, Rect)> {
    let texts = shapes.iter().flat_map(|shape| match shape {
        Shape::Vec(shapes) => texts(shapes),
        Shape::Text(text) => {
            let place = Rect::from_min_size(text.pos, text.galley.size());
            vec![(text.galley.text().to_owned(), place)]
        }
        _ => Vec::new(),
    });
    texts.collect()
}

/// For each row of text, how far its last character is from the first one. Empty rows are left out.
fn widths(shapes: &[Shape]) -> Vec<f32> {
    let widths = shapes.iter().flat_map(|shape| match shape {
        Shape::Vec(shapes) => widths(shapes),
        Shape::Text(text) => {
            let rows = text.galley.rows.iter().map(|row| &row.glyphs);
            let rows = rows.filter(|glyphs| glyphs.iter().any(|glyph| glyph.chr != ' '));
            let widths = rows.map(|glyphs| glyphs[glyphs.len() - 1].pos.x - glyphs[0].pos.x);
            widths.collect()
        }
        _ => Vec::new(),
    });
    widths.collect()
}

/// Characters that were painted although the text does not have them.
fn strange(texts: &[(String, Rect)]) -> String {
    let chars = texts.iter().flat_map(|(text, _)| text.chars());
    chars.filter(|c| !c.is_ascii() && *c != NOTE).collect()
}

#[test]
fn show____all_kinds_of_text____need_no_character_that_the_font_lacks() {
    let mut context = PanelContext::new();

    let shapes = draw(&mut context, &[ALL]);

    let texts = texts(&shapes);
    for part in ["Pumps", "pump-1", "let limit = 180.0;", "Warning", "old"] {
        assert!(texts.iter().any(|(text, _)| text == part), "{part}");
    }
    assert_eq!(strange(&texts), "");
}

#[test]
fn show____code____has_one_width_for_all_characters() {
    let mut context = PanelContext::new();
    let text = "`iiii` `WWWW`\n\n```\niiii\nWWWW\n└─→|\n```";

    let widths = widths(&draw(&mut context, &[text]));

    assert_eq!(widths.len(), 5, "{widths:?}");
    assert!(widths.iter().all(|width| *width == widths[0]), "{widths:?}");
}

#[test]
fn show____same_text_twice____has_no_ids_twice() {
    let mut context = PanelContext::new();

    let shapes = draw(&mut context, &[ALL, ALL]);

    let texts = texts(&shapes);
    let tables = texts.iter().filter(|(text, _)| text == "pump-1").count();
    assert_eq!(tables, 2);
    // egui writes this over widgets with the same ID, in debug builds.
    let clash = texts.iter().find(|(text, _)| text.contains("use of"));
    assert_eq!(clash, None);
}

#[test]
fn show____link_is_clicked____is_opened() {
    let mut context = PanelContext::new();
    let text = "[the manual](https://example.com/manual)";
    let (_, place) = texts(&draw(&mut context, &[text])).remove(0);

    let click = input(click(place.center().into()));
    let frame = context.run(click, |ui| panel(ui, &[text]));

    let manual = "https://example.com/manual".to_owned();
    assert_eq!(frame.outputs, [UiOutput::OpenUrl(manual)]);
}

#[test]
fn show____button_beside_code_is_clicked____copies_it_and_shows_a_check_mark() {
    let mut context = PanelContext::new();
    let before = texts(&draw(&mut context, &[CODE]));
    let code = before.iter().find(|(text, _)| text.contains("let"));
    let line = code.unwrap().1.center().y;

    // At the right end of the block, which is as wide as the panel.
    let click = input(click([583.0, line]));
    let frame = context.run(click, |ui| panel(ui, &[CODE]));
    let after = draw(&mut context, &[CODE]);

    let code = "let limit = 180.0;".to_owned();
    assert_eq!(frame.outputs, [UiOutput::CopyText(code)]);
    assert_eq!(strange(&texts(&after)), "");
    // Nothing else is a line with three points.
    let is_mark = |shape: &Shape| matches!(shape, Shape::Path(path) if path.points.len() == 3);
    assert!(after.iter().any(is_mark));
}

/// Parts of Markdown that can meet in any order, and now and then any text.
fn part() -> impl Strategy<Value = String> {
    let parts = vec![
        "# ",
        "- ",
        "  - ",
        "1. ",
        "> ",
        "|",
        "|---|---|",
        "| a | b |",
        "\n",
        "\n\n",
        "```",
        "```rust\n",
        "    ",
        "`",
        "**",
        "*",
        "_",
        "[",
        "]",
        "](https://a.b)",
        "(",
        ")",
        "![",
        "<b>",
        "<div>",
        "---",
        "===",
        "- [x] ",
        "[^1]",
        "[^1]: ",
        "~~",
        "$",
        "&amp;",
        "> [!NOTE]\n",
        "\\",
        "\t",
        "<!--",
        "word ",
        "é",
        "\u{0}",
        "\r",
    ];
    prop_oneof![
        8 => proptest::sample::select(parts).prop_map(str::to_owned),
        1 => any::<String>(),
    ]
}

#[test]
fn show____any_text____is_drawn() {
    // One for all cases, since its fonts take the most time.
    let context = RefCell::new(PanelContext::new());
    let parts = proptest::collection::vec(part(), 0..40);

    let result = TestRunner::default().run(&parts, |parts| {
        let text = parts.concat();
        let frame = context
            .borrow_mut()
            .run(input(vec![]), |ui| panel(ui, &[&text]));
        prop_assert!(!frame.primitives.is_empty());
        Ok(())
    });

    assert_eq!(result, Ok(()));
}

/// Without a limit, the last ones would take seconds, and more memory than there is.
#[rstest]
#[case::one_line("- ".repeat(20_000))]
#[case::quotes("> ".repeat(20_000))]
#[case::both("> - ".repeat(10_000))]
#[case::like_metadata(format!("---\na: b\n{}x\n---\n", "- ".repeat(20_000)))]
#[case::lines((0..300).map(|level| format!("{}- a\n", "  ".repeat(level))).collect())]
fn show____nested_too_deeply____is_shown_as_it_was_written(#[case] nested: String) {
    let text = format!("{nested}end");
    let mut context = PanelContext::new();

    let texts = texts(&draw(&mut context, &[&text]));

    assert_eq!(texts.len(), 1);
    assert!(texts[0].0.ends_with("end"));
}

#[test]
fn show____nested_like_usual____is_a_list() {
    let text: String = (0..8)
        .map(|level| format!("{}- item\n", "  ".repeat(level)))
        .collect();
    let mut context = PanelContext::new();

    let texts = texts(&draw(&mut context, &[&text]));

    let items = texts.iter().filter(|(text, _)| text == "item").count();
    assert_eq!(items, 8);
}
