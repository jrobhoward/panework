//! Pins the encoding. If one of these fails, the change breaks existing modules.
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    reason = "clippy.toml covers only #[test] functions, not the helpers here"
)]

use std::fmt::Debug;

use proptest::collection::vec;
use proptest::prelude::{any, proptest};
use pw_abi::commands::{self, AvailableCommands, ClosePanel, PanelCommand, StandardCommand};
use pw_abi::cursor;
use pw_abi::dialogs::{self, FileFilter, OpenFile, Question, SaveFile};
use pw_abi::menus;
use pw_abi::message::{
    self, Answer, AnswerResult, CommandRequest, Drag, DragEnd, DragStart, OpenFile as FileToOpen,
    Opened, PanelRequest, PanelState, Request, Selection, SelectionItem, ServiceCall,
    ServiceChange, ServiceRequest,
};
use pw_abi::status_line::{self, NewNotice, NewTask, NoticeLevel, TaskUpdate};
use pw_abi::{
    ABI_VERSION, AbiError, FrameIn, FrameOut, ImeArea, Primitive, TextureFilter, TextureOptions,
    TexturePatch, TextureWrap, UiEvent, UiOutput, Vertex, backend, button, decode, decode_known,
    encode, ime_purpose, modifier, scroll_source, scroll_unit, status, touch_phase,
};
use rstest::rstest;
use serde::Serialize;
use serde::de::DeserializeOwned;

const ONE: [u8; 4] = [0, 0, 0x80, 0x3f]; // 1.0_f32
const TWO: [u8; 4] = [0, 0, 0, 0x40]; // 2.0_f32

fn assert_encoding<T: Serialize + DeserializeOwned + PartialEq + Debug>(value: &T, bytes: &[u8]) {
    assert_eq!(encode(value).unwrap(), bytes);
    assert_eq!(&decode::<T>(bytes).unwrap(), value);
}

#[test]
fn constants____abi_version_2____keep_their_values() {
    assert_eq!(ABI_VERSION, 2);
    assert_eq!(
        [
            message::ATTACH,
            message::FRAME,
            message::SERVICE,
            message::COMMAND,
            message::SAVE_STATE,
            message::RESTORE_STATE,
            message::SERVICE_CHANGED,
            message::SELECTION_CHANGED,
            message::DRAG,
            message::DRAG_ENDED,
            message::SAVE_PANEL,
            message::PANEL_CLOSED,
            message::CLOSING,
            message::REQUEST,
            message::ANSWER,
            message::WOKEN,
            message::STANDARD_COMMAND,
            message::OPEN_FILE
        ],
        [
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18
        ]
    );
    assert_eq!(
        [
            status::OK,
            status::NOT_FOUND,
            status::BUSY,
            status::WRONG_THREAD,
            status::PROVIDER_FAILED,
            status::INTERNAL,
            status::NOT_SELECTED,
            status::UNAVAILABLE
        ],
        [0, 1, 2, 3, 4, 5, 6, 7]
    );
    assert_eq!([backend::METAL, backend::VULKAN, backend::DX12], [1, 2, 3]);
    assert_eq!(
        [
            modifier::ALT,
            modifier::CTRL,
            modifier::SHIFT,
            modifier::MAC_CMD,
            modifier::COMMAND
        ],
        [1, 2, 4, 8, 16]
    );
    assert_eq!(
        [
            button::PRIMARY,
            button::SECONDARY,
            button::MIDDLE,
            button::EXTRA1,
            button::EXTRA2
        ],
        [0, 1, 2, 3, 4]
    );
    assert_eq!(
        [scroll_unit::POINT, scroll_unit::LINE, scroll_unit::PAGE],
        [0, 1, 2]
    );
    assert_eq!(
        [
            touch_phase::START,
            touch_phase::MOVE,
            touch_phase::END,
            touch_phase::CANCEL
        ],
        [0, 1, 2, 3]
    );
    assert_eq!(
        [
            scroll_source::UNKNOWN,
            scroll_source::WHEEL,
            scroll_source::TRACKPAD,
            scroll_source::MOMENTUM
        ],
        [0, 1, 2, 3]
    );
    assert_eq!(
        [
            ime_purpose::NORMAL,
            ime_purpose::PASSWORD,
            ime_purpose::TERMINAL
        ],
        [0, 1, 2]
    );
    // Spot checks along the list.
    assert_eq!(
        [
            cursor::DEFAULT,
            cursor::TEXT,
            cursor::ALL_SCROLL,
            cursor::RESIZE_NORTH_EAST,
            cursor::ZOOM_OUT
        ],
        [0, 9, 18, 30, 34]
    );
}

#[rstest]
#[case(UiEvent::PointerMoved([1.0, 2.0]), [&[0][..], &ONE, &TWO].concat())]
#[case(UiEvent::PointerGone, vec![1])]
#[case(
    UiEvent::PointerButton { pos: [1.0, 2.0], button: 2, pressed: true, modifiers: 5 },
    [&[2][..], &ONE, &TWO, &[2, 1, 5]].concat()
)]
#[case(
    UiEvent::Scroll { delta: [1.0, 2.0], unit: 1, modifiers: 5, phase: 2, source: 3 },
    [&[3][..], &ONE, &TWO, &[1, 5, 2, 3]].concat()
)]
#[case(
    UiEvent::Key { key: "Z".into(), pressed: true, repeat: false, modifiers: 5, physical: Some("Y".into()) },
    b"\x04\x01Z\x01\x00\x05\x01\x01Y".to_vec()
)]
#[case(UiEvent::Text("é".into()), b"\x05\x02\xc3\xa9".to_vec())]
#[case(UiEvent::Copy, vec![6])]
#[case(UiEvent::Cut, vec![7])]
#[case(UiEvent::Paste("a".into()), b"\x08\x01a".to_vec())]
#[case(
    UiEvent::ImePreedit { text: "a".into(), active: Some([0, 300]) },
    b"\x09\x01a\x01\x00\xac\x02".to_vec()
)]
#[case(UiEvent::ImeCommit("a".into()), b"\x0a\x01a".to_vec())]
#[case(
    UiEvent::Touch { device: 300, id: 1, phase: 2, pos: [1.0, 2.0], force: Some(1.0) },
    [&[11, 0xac, 0x02, 1, 2][..], &ONE, &TWO, &[1], &ONE].concat()
)]
#[case(UiEvent::Zoom(2.0), [&[12][..], &TWO].concat())]
#[case(UiEvent::Rotate(1.0), [&[13][..], &ONE].concat())]
fn ui_event____each_variant____has_pinned_encoding(#[case] event: UiEvent, #[case] bytes: Vec<u8>) {
    assert_encoding(&event, &bytes);
}

#[test]
fn frame_in____all_fields____has_pinned_encoding() {
    let frame = FrameIn {
        panel_id: "p".into(),
        size: [1.0, 2.0],
        pixels_per_point: 2.0,
        time: 1.0,
        focused: true,
        dark_mode: false,
        modifiers: 5,
        max_texture_side: 300,
        events: vec![UiEvent::Copy],
    };
    let time = [0, 0, 0, 0, 0, 0, 0xf0, 0x3f];
    // The events are a list of byte strings.
    let rest = [1, 0, 5, 0xac, 0x02, 1, 1, 6];

    assert_encoding(
        &frame,
        &[&b"\x01p"[..], &ONE, &TWO, &TWO, &time, &rest].concat(),
    );
}

/// A frame whose events are these bytes.
fn with_events(events: &[&[u8]]) -> Vec<u8> {
    let frame = FrameIn {
        panel_id: "p".into(),
        size: [1.0, 2.0],
        pixels_per_point: 2.0,
        time: 1.0,
        focused: true,
        dark_mode: false,
        modifiers: 5,
        max_texture_side: 300,
        events: Vec::new(),
    };
    let mut bytes = encode(&frame).unwrap();
    assert_eq!(bytes.pop(), Some(0));
    bytes.extend(encode(&events).unwrap());
    bytes
}

/// A newer shell can have more kinds of events, and more to say about those that are known.
#[test]
fn frame_in____events_from_a_newer_shell____leaves_out_what_is_not_known() {
    let moved = [&[0][..], &ONE, &TWO, b"more"].concat();
    let bytes = with_events(&[&[6], &[200, 1, 2, 3], &moved, &[], &[7]]);

    let frame: FrameIn = decode(&bytes).unwrap();

    let known = [
        UiEvent::Copy,
        UiEvent::PointerMoved([1.0, 2.0]),
        UiEvent::Cut,
    ];
    assert_eq!(frame.events, known);
}

#[test]
fn frame_out____all_fields____has_pinned_encoding() {
    let frame = FrameOut {
        textures_set: vec![TexturePatch {
            id: 7,
            pos: Some([3, 4]),
            size: [1, 1],
            options: TextureOptions {
                magnification: TextureFilter::Linear,
                minification: TextureFilter::Nearest,
                wrap: TextureWrap::MirroredRepeat,
                mipmap: Some(TextureFilter::Linear),
            },
            rgba: vec![10, 20, 30, 40],
        }],
        textures_free: vec![300],
        primitives: vec![Primitive {
            clip_rect: [1.0, 1.0, 2.0, 2.0],
            texture_id: 7,
            indices: vec![0, 1, 0x0403_0201],
            vertices: vec![8, 9],
        }],
        cursor: 3,
        ime: Some(ImeArea {
            rect: [1.0, 1.0, 2.0, 2.0],
            cursor_rect: [2.0, 2.0, 1.0, 1.0],
            purpose: 1,
            interrupt: true,
        }),
        repaint_after_ms: Some(16),
        outputs: vec![UiOutput::CopyText("a".into())],
    };

    assert_encoding(
        &frame,
        &[
            // One patch: id, position, size, options, pixels.
            &[1, 7, 1, 3, 4, 1, 1, 1, 0, 2, 1, 1, 4, 10, 20, 30, 40][..],
            // One freed texture.
            &[1, 0xac, 0x02],
            // One mesh: clip rectangle, texture, indices, vertex bytes.
            &[1],
            &ONE,
            &ONE,
            &TWO,
            &TWO,
            // The indices have four bytes each.
            &[7, 12, 0, 0, 0, 0, 1, 0, 0, 0, 1, 2, 3, 4, 2, 8, 9],
            // Cursor, then the input method's area.
            &[3, 1],
            &ONE,
            &ONE,
            &TWO,
            &TWO,
            &TWO,
            &TWO,
            &ONE,
            &ONE,
            &[1, 1],
            // Repaint delay, then the outputs as a list of byte strings.
            &[1, 16, 1, 3, 0, 1, b'a'],
        ]
        .concat(),
    );
}

#[test]
fn primitive____part_of_an_index____is_malformed() {
    let mut bytes = encode(&Primitive {
        clip_rect: [1.0; 4],
        texture_id: 7,
        indices: vec![1],
        vertices: Vec::new(),
    })
    .unwrap();
    let length = bytes.iter().position(|byte| *byte == 4).unwrap();
    bytes[length] = 3;
    bytes.remove(length + 1);

    assert_eq!(decode::<Primitive>(&bytes), Err(AbiError::Malformed));
}

#[rstest]
#[case(UiOutput::CopyText("é".into()), b"\x00\x02\xc3\xa9")]
#[case(UiOutput::OpenUrl("a".into()), b"\x01\x01a")]
#[case(UiOutput::TakeKeys(vec!["F3".into()]), b"\x02\x01\x02F3")]
fn ui_output____each_variant____has_pinned_encoding(
    #[case] output: UiOutput,
    #[case] bytes: &[u8],
) {
    assert_encoding(&output, bytes);
}

/// A drawn frame with these bytes as outputs.
fn with_outputs(outputs: &[&[u8]]) -> Vec<u8> {
    let mut bytes = encode(&FrameOut::default()).unwrap();
    assert_eq!(bytes.pop(), Some(0));
    bytes.extend(encode(&outputs).unwrap());
    bytes
}

/// A module can be newer than the shell.
#[test]
fn frame_out____outputs_from_a_newer_module____leaves_out_what_is_not_known() {
    let bytes = with_outputs(&[&[200, 1, 2], b"\x00\x01amore", &[], b"\x01\x01b"]);

    let frame: FrameOut = decode(&bytes).unwrap();

    let known = [
        UiOutput::CopyText("a".into()),
        UiOutput::OpenUrl("b".into()),
    ];
    assert_eq!(frame.outputs, known);
}

#[test]
fn requests____all_fields____have_pinned_encoding() {
    let service = ServiceRequest {
        service: "s".into(),
        method: "m".into(),
        payload: vec![0xff, 0],
    };
    let command = CommandRequest {
        command_id: "c".into(),
    };

    assert_encoding(&service, b"\x01s\x01m\x02\xff\x00");
    let call = service.from_module("é");
    assert_encoding(&call, b"\x02\xc3\xa9\x01s\x01m\x02\xff\x00");
    assert_encoding(&command, b"\x01c");
}

#[test]
fn vertex____known_values____has_pinned_layout() {
    let vertex = Vertex {
        pos: [1.0, 2.0],
        uv: [2.0, 1.0],
        rgba: [1, 2, 3, 4],
    };

    let bytes = vertex.to_le_bytes();

    assert_eq!(
        bytes[..],
        [&ONE[..], &TWO, &TWO, &ONE, &[1, 2, 3, 4]].concat()
    );
    assert_eq!(Vertex::from_le_bytes(&bytes), vertex);
}

#[test]
fn service_change____encoded____has_pinned_bytes() {
    let change = ServiceChange {
        service: "a.b".into(),
    };

    assert_encoding(&change, &[3, b'a', b'.', b'b']);
}

#[test]
fn selection____encoded____has_pinned_bytes() {
    let item = SelectionItem {
        kind: "a.b".into(),
        data: vec![7, 8],
    };

    assert_encoding(&Selection::default(), &[0]);
    assert_encoding(
        &Selection { items: vec![item] },
        &[1, 3, b'a', b'.', b'b', 2, 7, 8],
    );
}

#[test]
fn panel_messages____encoded____have_pinned_bytes() {
    let request = PanelRequest {
        panel_id: "p#2".into(),
    };
    let state = PanelState {
        panel_id: "p#2".into(),
        title: "é".into(),
        modified: true,
    };

    assert_encoding(&request, b"\x03p#2");
    assert_encoding(&state, b"\x03p#2\x02\xc3\xa9\x01");
}

#[test]
fn open_file____encoded____has_pinned_bytes() {
    let file = FileToOpen { path: "/é".into() };
    let refused = Opened {
        refused: Some("no".into()),
    };

    assert_encoding(&file, b"\x03/\xc3\xa9");
    assert_encoding(&refused, b"\x01\x02no");
    assert_encoding(&Opened { refused: None }, b"\x00");
}

#[test]
fn drag____encoded____has_pinned_bytes() {
    let item = SelectionItem {
        kind: message::kind::TEXT.into(),
        data: vec![7],
    };
    let start = DragStart {
        label: "l".into(),
        items: vec![item.clone()],
    };
    let mut drag = Drag {
        pos: [1.0, 2.0],
        kinds: vec!["k".into()],
        dropped: None,
    };

    assert_encoding(&start, b"\x01l\x01\x04text\x01\x07");
    assert_encoding(&drag, &[&ONE[..], &TWO, b"\x01\x01k\x00"].concat());
    drag.dropped = Some(vec![item]);
    assert_encoding(
        &drag,
        &[&ONE[..], &TWO, b"\x01\x01k\x01\x01\x04text\x01\x07"].concat(),
    );
    assert_encoding(&DragEnd { accepted: true }, &[1]);
    assert_eq!(message::kind::FILE, "file");
}

#[test]
fn decode____message_cut_short_anywhere____is_malformed() {
    let bytes = encode(&ServiceRequest {
        service: "notes.store".into(),
        method: "list".into(),
        payload: vec![1, 2, 3],
    })
    .unwrap();

    for len in 0..bytes.len() {
        let result = decode::<ServiceRequest>(&bytes[..len]);

        assert_eq!(result, Err(AbiError::Malformed));
    }
}

#[test]
fn decode____extra_bytes____are_rejected() {
    let result = decode::<CommandRequest>(b"\x01cxyz");

    assert_eq!(result, Err(AbiError::TrailingBytes(3)));
}

/// A newer shell can have added fields.
#[test]
fn decode_known____extra_bytes____are_left_out() {
    let command = CommandRequest {
        command_id: "c".into(),
    };

    assert_eq!(decode_known(b"\x01cxyz"), Ok(command));
    let cut_short = decode_known::<CommandRequest>(b"\x02c");
    assert_eq!(cut_short, Err(AbiError::Malformed));
}

#[test]
fn decode____huge_declared_lengths____are_malformed() {
    // A list that claims u64::MAX items, without the items.
    let bytes = [0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01];

    let result = decode::<FrameOut>(&bytes);

    assert_eq!(result, Err(AbiError::Malformed));
}

#[test]
fn request_messages____encoded____have_pinned_bytes() {
    let request = Request {
        id: 300,
        call: ServiceCall {
            caller: "c".into(),
            service: "s".into(),
            method: "m".into(),
            payload: vec![1, 2],
        },
    };
    let answer = |result| Answer { id: 1, result };

    assert_encoding(&request, b"\xac\x02\x01c\x01s\x01m\x02\x01\x02");
    assert_encoding(&answer(AnswerResult::Done(vec![9])), b"\x01\x00\x01\x09");
    assert_encoding(
        &answer(AnswerResult::Failed("é".into())),
        b"\x01\x01\x02\xc3\xa9",
    );
}

#[test]
fn dialogs____encoded____have_pinned_bytes() {
    let question = Question {
        title: "t".into(),
        text: "é".into(),
        buttons: vec!["a".into(), "b".into()],
    };
    let filters = vec![FileFilter {
        name: "n".into(),
        extensions: vec!["e".into()],
    }];
    let open = OpenFile {
        title: "t".into(),
        filters: filters.clone(),
    };
    let save = SaveFile {
        title: "t".into(),
        file_name: "f".into(),
        filters,
    };

    assert_eq!(dialogs::SERVICE, "shell.dialogs");
    assert_eq!(dialogs::VERSION, [1, 0, 0]);
    assert_eq!(
        [dialogs::ASK, dialogs::OPEN_FILE, dialogs::SAVE_FILE],
        ["ask", "open_file", "save_file"]
    );
    assert_encoding(&question, b"\x01t\x02\xc3\xa9\x02\x01a\x01b");
    assert_encoding(&open, b"\x01t\x01\x01n\x01\x01e");
    assert_encoding(&save, b"\x01t\x01f\x01\x01n\x01\x01e");
    // The answers.
    assert_encoding(&Some(300_u32), b"\x01\xac\x02");
    assert_encoding(&None::<u32>, b"\x00");
    assert_encoding(&Some("/f".to_owned()), b"\x01\x02/f");
}

#[test]
fn commands____encoded____have_pinned_bytes() {
    use StandardCommand::{Find, Redo, SaveAs, Undo};
    let available = AvailableCommands {
        panel_id: "p".into(),
        commands: vec![Undo, Redo, Find, SaveAs],
    };
    let command = PanelCommand {
        panel_id: "p".into(),
        command: Find,
    };

    assert_eq!(commands::SERVICE, "shell.commands");
    assert_eq!(commands::VERSION, [1, 2, 0]);
    assert_eq!(commands::SET_AVAILABLE, "set_available");
    assert_eq!(commands::CLOSE_PANEL, "close_panel");
    assert_encoding(&available, b"\x01p\x04\x00\x01\x02\x03");
    assert_encoding(&command, b"\x01p\x02");
    let close = ClosePanel {
        panel_id: "p".into(),
    };
    assert_encoding(&close, b"\x01p");
}

#[test]
fn menus____encoded____have_pinned_bytes() {
    assert_eq!(menus::SERVICE, "shell.menus");
    assert_eq!(menus::VERSION, [1, 0, 0]);
    assert_eq!(menus::SHOW, "show");
    // The request and the answer.
    assert_encoding(&(), b"");
}

#[test]
fn status_line____encoded____has_pinned_bytes() {
    let notice = |level| NewNotice {
        level,
        text: "é".into(),
    };
    let task = NewTask {
        title: "t".into(),
        can_cancel: true,
    };
    let update = |progress| TaskUpdate {
        id: 300,
        text: "x".into(),
        progress,
    };

    assert_eq!(status_line::SERVICE, "shell.status");
    assert_eq!(status_line::VERSION, [1, 0, 0]);
    assert_eq!(
        [
            status_line::SET_TEXT,
            status_line::NOTIFY,
            status_line::START_TASK,
            status_line::UPDATE_TASK,
            status_line::END_TASK
        ],
        [
            "set_text",
            "notify",
            "start_task",
            "update_task",
            "end_task"
        ]
    );
    assert_encoding(&notice(NoticeLevel::Info), b"\x00\x02\xc3\xa9");
    assert_encoding(&notice(NoticeLevel::Warning), b"\x01\x02\xc3\xa9");
    assert_encoding(&task, b"\x01t\x01");
    assert_encoding(&update(None), b"\xac\x02\x01x\x00");
    let whole = [&b"\xac\x02\x01x\x01"[..], &ONE].concat();
    assert_encoding(&update(Some(1.0)), &whole);
    // The text of the status line, the ID of a task, and the answer when one is over.
    assert_encoding(&"é".to_owned(), b"\x02\xc3\xa9");
    assert_encoding(&300_u64, b"\xac\x02");
    assert_encoding(&true, b"\x01");
}

proptest! {
    #[test]
    fn decode____arbitrary_bytes____never_panics(bytes in vec(any::<u8>(), 0..512)) {
        let _ = decode::<AvailableCommands>(&bytes);
        let _ = decode::<ClosePanel>(&bytes);
        let _ = decode::<PanelCommand>(&bytes);
        let _ = decode::<NewNotice>(&bytes);
        let _ = decode::<NewTask>(&bytes);
        let _ = decode::<TaskUpdate>(&bytes);
        let _ = decode::<Question>(&bytes);
        let _ = decode::<OpenFile>(&bytes);
        let _ = decode::<SaveFile>(&bytes);
        let _ = decode::<FrameIn>(&bytes);
        let _ = decode_known::<FrameIn>(&bytes);
        let _ = decode::<FrameIn>(&with_events(&[&bytes]));
        let _ = decode::<FrameOut>(&bytes);
        let _ = decode::<FrameOut>(&with_outputs(&[&bytes]));
        let _ = decode::<ServiceRequest>(&bytes);
        let _ = decode_known::<ServiceCall>(&bytes);
        let _ = decode::<CommandRequest>(&bytes);
        let _ = decode::<PanelRequest>(&bytes);
        let _ = decode::<PanelState>(&bytes);
        let _ = decode::<Request>(&bytes);
        let _ = decode::<Answer>(&bytes);
    }
}
