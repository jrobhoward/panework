#![allow(non_snake_case)]

use panework::egui::Rgba;

use super::*;
use crate::buffer::Pos;
use crate::text::Indent;

const INDENT: Indent = Indent {
    width: 4,
    with_tabs: false,
};

fn rust() -> Syntax {
    let mut syntax = Syntax::default();
    syntax.set_path(Some(Path::new("a.rs")));
    syntax
}

/// The parts of a line, after what came before it.
fn parts(syntax: &mut Syntax, text: &mut Text, line: usize) -> Vec<Part> {
    syntax.follow(text);
    while !syntax.reach(text.buffer(), line) {}
    syntax.parts(text.buffer(), line)
}

#[test]
fn parts____comment_opened_and_closed_above____change() {
    let mut text = Text::new("\n1\n1", INDENT);
    let mut syntax = rust();
    assert_eq!(parts(&mut syntax, &mut text, 2), [(0..1, Token::Value)]);

    text.type_text("/*");

    assert_eq!(parts(&mut syntax, &mut text, 2), [(0..1, Token::Comment)]);
    text.set_cursor(Pos::new(1, 1));
    text.type_text("*/");
    assert_eq!(parts(&mut syntax, &mut text, 1), [(0..3, Token::Comment)]);
    assert_eq!(parts(&mut syntax, &mut text, 2), [(0..1, Token::Value)]);
}

#[test]
fn parts____lines_removed____are_those_of_the_new_lines() {
    let mut text = Text::new("/*\n*/\nlet a;", INDENT);
    let mut syntax = rust();
    assert_eq!(parts(&mut syntax, &mut text, 2), [(0..3, Token::Keyword)]);

    text.replace(Pos::START..Pos::new(1, 0), "");

    assert_eq!(parts(&mut syntax, &mut text, 1), [(0..3, Token::Keyword)]);
    assert!(parts(&mut syntax, &mut text, 9).is_empty());
}

#[test]
fn set_path____other_language____reads_it_anew() {
    let mut text = Text::new("# a", INDENT);
    let mut syntax = Syntax::default();
    assert!(parts(&mut syntax, &mut text, 0).is_empty());

    syntax.set_path(Some(Path::new("a.py")));
    assert_eq!(parts(&mut syntax, &mut text, 0), [(0..3, Token::Comment)]);
    syntax.set_path(Some(Path::new("a.md")));

    assert_eq!(parts(&mut syntax, &mut text, 0), [(0..3, Token::Name)]);
}

#[test]
fn reach____very_many_lines____takes_several_frames() {
    let count = 3 * MAX_READ / MIN_COST;
    let mut text = Text::new(&"1\n".repeat(count), INDENT);
    let mut syntax = rust();
    syntax.follow(&mut text);
    let last = count - 1;

    assert!(!syntax.reach(text.buffer(), last));
    assert!(syntax.parts(text.buffer(), last).is_empty());
    assert!(!syntax.reach(text.buffer(), last));

    assert!(syntax.reach(text.buffer(), last));
    assert_eq!(syntax.parts(text.buffer(), last).len(), 1);
}

#[test]
fn parts____very_long_lines____have_colours_at_their_start() {
    let long = "1 é ".repeat(MAX_COLORED);
    let mut text = Text::new(&format!("/* {long} */\n{long}"), INDENT);
    let mut syntax = rust();

    let first = parts(&mut syntax, &mut text, 0);
    let second = parts(&mut syntax, &mut text, 1);

    // The end of the comment counts, although it has no colour.
    assert!(first.iter().all(|(_, token)| *token == Token::Comment));
    assert!(second.iter().all(|(_, token)| *token == Token::Value));
    let all = [first, second].concat();
    assert!(all.iter().all(|(range, _)| range.end <= MAX_COLORED));
}

/// How well two colours can be told apart, as WCAG defines it.
fn contrast(one: Color32, other: Color32) -> f32 {
    let luminance = |color: Color32| {
        let color = Rgba::from(color);
        0.2126 * color.r() + 0.7152 * color.g() + 0.0722 * color.b()
    };
    let (one, other) = (luminance(one), luminance(other));
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

#[test]
fn color____each_token____can_be_read_on_the_background() {
    use Token::{Comment, Keyword, Name, Text, Type, Value};
    for visuals in [Visuals::light(), Visuals::dark()] {
        let background = visuals.text_edit_bg_color();
        for token in [Comment, Text, Value, Keyword, Type, Name] {
            let contrast = contrast(token.color(&visuals), background);
            assert!(contrast >= 4.5, "{token:?}: {contrast}");
        }
    }
}
