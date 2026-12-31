#![allow(non_snake_case)]

use modshell_abi::status;

use super::*;
use crate::egui::{Context, RawInput, TextEdit};
use crate::host::host_tests::host;
use crate::panel::fonts;

/// What happens in a frame.
#[derive(Clone, Copy)]
enum Step {
    Nothing,
    Type(&'static str),
    Run(StandardCommand),
    /// Something else gets the focus.
    Leave,
}

/// The text of a field after each of the steps. The field has the focus at first.
fn texts_after(steps: &[Step]) -> Vec<String> {
    let ctx = Context::default();
    // Without a font, egui 0.35 loses the place of the cursor.
    ctx.set_fonts(fonts());
    let mut text = String::new();
    let mut frame = |number: u8, step| {
        let events = match step {
            Step::Type(typed) => vec![Event::Text(typed.to_owned())],
            _ => vec![],
        };
        let input = RawInput {
            // Long enough for a step that can be undone.
            time: Some(2.0 * f64::from(number)),
            events,
            ..RawInput::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let field = ui.make_persistent_id("field");
            if let Step::Run(command) = step {
                undo_in_text_field(ui, field, command);
            }
            let other = ui.button("other");
            let field = ui.add(TextEdit::multiline(&mut text).id(field));
            if number == 0 {
                field.request_focus();
            }
            if matches!(step, Step::Leave) {
                other.request_focus();
            }
        });
        output.textures_delta.clear();
        text.clone()
    };
    frame(0, Step::Nothing);
    let steps = (1..).zip(steps);
    steps.map(|(number, step)| frame(number, *step)).collect()
}

#[test]
fn undo_in_text_field____field_has_the_focus____typing_goes_on_at_the_same_place() {
    use StandardCommand::{Redo, Undo};
    use Step::{Nothing, Run, Type};

    let typed = [Type("one"), Nothing, Type(" two"), Nothing];
    let steps = [Run(Undo), Run(Redo), Run(Redo), Run(Undo), Type("!")];
    let texts = texts_after(&[&typed[..], &steps[..]].concat());

    let expected = ["one", "one two", "one two", "one", "one!"];
    assert_eq!(texts[typed.len()..], expected);
}

#[test]
fn undo_in_text_field____something_else_has_the_focus____field_gets_it() {
    use StandardCommand::{Find, Undo};
    use Step::{Leave, Nothing, Run, Type};

    let texts = texts_after(&[
        Type("one"),
        Nothing,
        Type(" two"),
        Leave,
        Type("lost"),
        Run(Find),
        Type("lost"),
        Run(Undo),
        Type("!"),
    ]);

    assert_eq!(texts[4..], ["one two", "one two", "one two", "one", "one!"]);
}

#[test]
fn set_available_commands____refused____returns_the_reason() {
    let mut code = status::NOT_FOUND;

    let result = host(&mut code).set_available_commands("p", &[StandardCommand::Undo]);

    assert_eq!(result, Err(CallError::NotFound));
}
