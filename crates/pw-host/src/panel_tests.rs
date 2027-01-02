#![allow(non_snake_case)]

use egui::vec2;
use rstest::rstest;

use super::*;

#[rstest]
#[case("https://example.com", true)]
#[case("HTTP://example.com", true)]
#[case("mailto:a@example.com", true)]
#[case("file:///etc/passwd", false)]
#[case("/usr/bin/true", false)]
#[case("", false)]
fn is_web_address____each_scheme____allows_only_the_web(#[case] url: &str, #[case] allowed: bool) {
    assert_eq!(is_web_address(url), allowed);
}

#[test]
fn last_of_each____many_outputs____opens_only_one_page() {
    let url = |name: &str| UiOutput::OpenUrl(name.to_owned());
    let text = |text: &str| UiOutput::CopyText(text.to_owned());

    let keys = UiOutput::TakeKeys(vec!["F3".to_owned()]);

    let outputs = Outputs::last_of_each(vec![url("a"), text("b"), keys, url("c"), text("d")]);

    let expected = Outputs {
        text: Some("d".to_owned()),
        url: Some("c".to_owned()),
        keys: vec!["F3".to_owned()],
    };
    assert_eq!(outputs, expected);
}

const AREA: ImeArea = ImeArea {
    rect: [1.0, 2.0, 30.0, 20.0],
    cursor_rect: [5.0, 2.0, 5.0, 20.0],
    purpose: ime_purpose::NORMAL,
    interrupt: false,
};

#[rstest]
#[case(ime_purpose::NORMAL, IMEPurpose::Normal)]
#[case(ime_purpose::PASSWORD, IMEPurpose::Password)]
#[case(ime_purpose::TERMINAL, IMEPurpose::Terminal)]
#[case::not_known(200, IMEPurpose::Normal)]
fn ime_output____each_purpose____is_the_one_of_egui(
    #[case] purpose: u8,
    #[case] expected: IMEPurpose,
) {
    let area = ImeArea { purpose, ..AREA };

    let output = ime_output(area, vec2(100.0, 50.0)).unwrap();

    assert_eq!(output.purpose, expected);
    assert_eq!(output.cursor_rect.min, pos2(105.0, 52.0));
}

#[test]
fn show_again____input_method_was_interrupted____goes_on_from_there() {
    let area = ImeArea {
        interrupt: true,
        ..AREA
    };
    let mut drawn = Drawn {
        shown_in: 1,
        rect: Rect::ZERO,
        redraws: 0,
        repaint_at: None,
        input: FrameIn {
            panel_id: "p".to_owned(),
            size: [1.0, 1.0],
            pixels_per_point: 1.0,
            time: 0.0,
            focused: true,
            dark_mode: true,
            modifiers: 0,
            max_texture_side: 1,
            events: Vec::new(),
        },
        drag: None,
        accepts: false,
        meshes: Vec::new(),
        cursor: CursorIcon::Text,
        ime: ime_output(area, Vec2::ZERO),
        taken: Vec::new(),
    };
    assert!(drawn.ime.unwrap().should_interrupt_composition);

    drawn.show_again(2);

    assert_eq!(drawn.shown_in, 2);
    assert!(!drawn.ime.unwrap().should_interrupt_composition);
}
