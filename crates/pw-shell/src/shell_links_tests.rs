#![allow(non_snake_case)]

use egui::{CursorIcon, OutputCommand};

use super::*;

/// What the links of `crashy` lead to, if it is the only panel.
const PAGE: &str = "https://docs.rs/egui";

impl Window {
    /// Whether the pointer is over a link when it is moved there.
    fn is_link(&mut self, pos: Pos2) -> bool {
        self.frame(vec![Event::PointerMoved(pos)]);
        let output = self.frame(vec![]);
        output.platform_output.cursor_icon == CursorIcon::PointingHand
    }
}

/// Clicks along the row with the links, and returns what the system was asked to open, without repetitions. `None` stands
/// for a link that leads nowhere. The first link starts at the left, and egui leaves no gap between them.
fn click_links(window: &mut Window) -> Vec<Option<String>> {
    // Well below the tab, which has the same pointer as a link, also a little beside it.
    let top = window.panel("crashy.main").top() + 20.0;
    let mut rows = (0_u8..120).map(|row| top + 4.0 * f32::from(row));
    let y = rows.find(|y| window.is_link(pos2(20.0, *y)));
    let y = y.expect("the panel should have a link");
    let mut opened = Vec::new();
    for x in (20_u16..700).step_by(20) {
        let pos = pos2(f32::from(x), y);
        if !window.is_link(pos) {
            break;
        }
        let events = [vec![button(pos, true)], vec![button(pos, false)], vec![]];
        let links = events.map(|events| addresses(&window.frame(events)));
        opened.push(links.concat().pop());
    }
    opened.dedup();
    opened
}

fn addresses(output: &FullOutput) -> Vec<String> {
    let commands = output.platform_output.commands.iter();
    commands
        .filter_map(|command| match command {
            OutputCommand::OpenUrl(link) => Some(link.url.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn links____clicked_in_a_panel____open_web_pages_but_no_files() {
    let mut window = Window::new(ModulesDir::new().with_module("crashy"));
    window.shell.open_tab("crashy.main".to_owned());
    window.wait();

    let opened = click_links(&mut window);

    assert_eq!(opened, [Some(PAGE.to_owned()), None]);
}
