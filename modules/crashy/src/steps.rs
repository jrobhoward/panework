//! What a module does with the shell, step by step, and what comes of it. The same list is run twice: by a test of this
//! module with the harness of `panework`, and by a test of `pw-host` with the real shell and this module as a
//! library. So the harness can't allow something that the shell refuses.

/// The module that is tested.
pub(crate) const MODULE: &str = r#"{ "manifest_version": 1, "id": "a", "version": "1.0.0", "abi": 2,
    "requires": [{ "service": "peer.relay", "version": "^1" }, { "service": "shell.dialogs", "version": "^1.0" },
        { "service": "shell.status", "version": "^1.0" }, { "service": "shell.commands", "version": "^1.2" },
        { "service": "shell.menus", "version": "^1.0" }],
    "contributes": {
        "files": [{ "title": "Text", "extensions": ["txt"] }],
        "commands": [
            { "id": "crashy.panic", "title": "T" }, { "id": "a.drag-other", "title": "T" },
            { "id": "a.later", "title": "T" }, { "id": "a.animate", "title": "T" },
            { "id": "a.take-keys", "title": "T" },
            { "id": "a.needy", "title": "T", "needs": "crashy.text" },
            { "id": "a.announce", "title": "T" }, { "id": "a.select", "title": "T" },
            { "id": "a.deselect", "title": "T" }, { "id": "a.run-needy", "title": "T" },
            { "id": "a.peer-refuse", "title": "T" }, { "id": "a.request-refuse", "title": "T" },
            { "id": "a.request-never", "title": "T" }, { "id": "a.ask", "title": "T" },
            { "id": "a.open-file", "title": "T" }, { "id": "a.save-file", "title": "T" },
            { "id": "a.call-dialogs", "title": "T" }, { "id": "a.start-task", "title": "T" },
            { "id": "a.start-fixed-task", "title": "T" }, { "id": "a.step-task", "title": "T" },
            { "id": "a.end-task", "title": "T" }, { "id": "a.status", "title": "T" },
            { "id": "a.clear-status", "title": "T" }, { "id": "a.notify", "title": "T" },
            { "id": "a.warn", "title": "T" }, { "id": "a.offer", "title": "T" },
            { "id": "a.offer-nothing", "title": "T" }, { "id": "a.offer-settings", "title": "T" },
            { "id": "a.offer-properties", "title": "T" }, { "id": "a.show-properties", "title": "T" },
            { "id": "a.offer-copy", "title": "T" }, { "id": "a.offer-other", "title": "T" },
            { "id": "a.open-copy", "title": "T" }, { "id": "a.show-copy", "title": "T" },
            { "id": "a.close-copy", "title": "T" },
            { "id": "a.show-other", "title": "T" }, { "id": "a.show-settings", "title": "T" },
            { "id": "a.modify", "title": "T" }, { "id": "a.reload", "title": "T" },
            { "id": "a.show-menu", "title": "T" }, { "id": "a.keep-menu", "title": "T" },
            { "id": "a.peer-who", "title": "T" }, { "id": "a.request-who", "title": "T" }],
        "context_menus": [{ "kind": "crashy.text", "command": "a.needy" },
            { "kind": "crashy.text", "command": "a.ask" }],
        "panels": [{ "id": "a.main", "title": "Main" }, { "id": "a.copies", "title": "Copy", "many": true }],
        "settings": [{ "id": "a.settings", "title": "Settings" }],
        "properties": [{ "id": "a.properties", "kind": "crashy.text", "title": "Text" },
            { "id": "a.others", "kind": "crashy.other", "title": "Other" }] } }"#;

/// One thing that the user or another module does.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Step {
    /// The user runs a command of the module: what follows after `a.`.
    Run(&'static str),
    /// Another module selects a text.
    Select,
    /// The other module selects nothing any more.
    Deselect,
    /// The service `peer.relay` has changed.
    Change,
    /// The user clicks a button of the dialog, by number.
    Button(usize),
    /// The user chooses a file.
    File(&'static str),
    /// The user opens a file with this name.
    Open(&'static str),
    /// The user closes the dialog.
    Nothing,
    /// The dialog can't be shown.
    NotShown(&'static str),
    /// The user cancels the oldest task.
    Cancel,
    /// The user wants a panel to undo something.
    Undo(&'static str),
    /// The user saves the changes in a panel.
    Save(&'static str),
    /// The user closes a panel.
    Close(&'static str),
    /// The user clicks into the middle of the panel `a.main` with the other button of the mouse.
    RightClick,
    /// The user puts a finger on the same place, and lifts it after a second.
    LongTouch,
    /// The user closes the menu.
    CloseMenu,
    /// The user clicks "Call itself" in a panel.
    CallItself(&'static str),
    /// The user drags "Drag me" in the panel `a.main` to its middle.
    Drag,
    /// Nothing happens for a while.
    Idle,
    /// The user closes the shell.
    Exit,
}

/// What can be seen in the shell.
#[derive(Debug, Clone, Copy)]
pub(crate) enum See {
    /// Whether a text is selected.
    HasSelection,
    /// The pages of the module with properties of what is selected, by ID.
    Properties,
    /// The commands in the menu for what is selected, by ID.
    Menu,
    /// The title of the dialog, and its buttons or the name of the file.
    Dialog,
    Status,
    /// How many notifications there are.
    Notices,
    /// The title of each task, how far it is, and whether it was cancelled.
    Tasks,
    /// The title of a panel, and whether it is modified.
    Title(&'static str),
    /// Whether the module has drawn the panel `a.main` since the last look.
    Drawn,
    /// The same, but this waits for it.
    DrawnLater,
    /// Whether a panel can undo something.
    CanUndo(&'static str),
    /// Whether the panel `a.main` takes keys that are a shortcut elsewhere.
    Takes(&'static str),
}

/// The shell, or what stands in for it.
pub(crate) trait Stage {
    /// Does it, and lets the shell go on until nothing happens any more.
    fn act(&mut self, step: Step);

    /// The answer to the last call that the module has made, which is its saved state.
    fn last_answer(&mut self) -> String;

    fn see(&mut self, what: See) -> String;
}

/// Runs all steps, and compares what the module remembers after each one.
pub(crate) fn play(stage: &mut impl Stage) {
    for (step, expected) in STEPS {
        match step {
            Ok(step) => {
                stage.act(*step);
                assert_eq!(stage.last_answer(), *expected, "after {step:?}");
            }
            Err(what) => assert_eq!(stage.see(*what), *expected, "{what:?}"),
        }
    }
}

/// `Ok` is something to do, and `Err` something to look at.
type Entry = (Result<Step, See>, &'static str);

const fn act(step: Step, answer: &'static str) -> Entry {
    (Ok(step), answer)
}

const fn see(what: See, expected: &'static str) -> Entry {
    (Err(what), expected)
}

const COPY: &str = "a.copies#1";
const NOT_SELECTED: &str = "nothing suitable is selected";
const FAILED: &str = "the other module failed";
const NOT_FOUND: &str = "not found";

const STEPS: &[Entry] = &[
    // Input, and reasons to draw a panel.
    see(See::Drawn, "true"),
    act(Step::Idle, ""),
    see(See::Drawn, "false"),
    act(Step::CallItself("a.main"), "busy"),
    see(See::Drawn, "true"),
    act(Step::Drag, "the drag ended, accepted: true"),
    act(Step::Run("drag-other"), "the drag ended, accepted: true"),
    act(Step::Drag, "the drag ended, accepted: false"),
    see(See::Drawn, "true"),
    act(Step::Idle, "the drag ended, accepted: false"),
    see(See::Drawn, "false"),
    act(Step::Run("later"), "the drag ended, accepted: false"),
    see(See::Drawn, "true"),
    see(See::DrawnLater, "true"),
    // Services of others.
    act(Step::Run("announce"), NOT_FOUND),
    act(Step::Run("peer-refuse"), FAILED),
    act(Step::Run("request-refuse"), "no answer: refused on purpose"),
    act(Step::Run("request-never"), "requested"),
    act(Step::Run("peer-who"), "called by a"),
    act(Step::Run("request-who"), "called by a"),
    act(Step::Change, "peer.relay changed, number 1"),
    act(Step::Run("run-needy"), NOT_FOUND),
    // The selection.
    act(Step::Run("select"), "done"),
    see(See::HasSelection, "true"),
    see(See::Drawn, "true"),
    act(Step::Deselect, "done"),
    see(See::Drawn, "false"),
    see(See::HasSelection, "true"),
    act(Step::Select, r#"selected ["crashy.text"], number 2"#),
    see(See::Drawn, "true"),
    act(Step::Run("deselect"), "done"),
    see(See::HasSelection, "true"),
    act(Step::Deselect, "selected [], number 3"),
    see(See::HasSelection, "false"),
    see(See::Properties, ""),
    // Menus for what is selected.
    act(Step::RightClick, NOT_SELECTED),
    act(Step::Select, r#"selected ["crashy.text"], number 4"#),
    see(See::Properties, "a.properties"),
    act(Step::RightClick, NOT_SELECTED),
    see(See::Menu, ""),
    act(Step::Run("select"), "done"),
    act(Step::Run("show-menu"), NOT_FOUND),
    act(Step::RightClick, "done"),
    see(See::Menu, "a.needy, a.ask"),
    act(Step::CloseMenu, "done"),
    see(See::Menu, ""),
    act(Step::LongTouch, "done"),
    see(See::Menu, "a.needy, a.ask"),
    act(Step::CloseMenu, "done"),
    see(See::Menu, ""),
    act(Step::RightClick, "done"),
    act(Step::Select, r#"selected ["crashy.text"], number 5"#),
    see(See::Menu, ""),
    act(Step::Run("select"), "done"),
    // A module that asks again and again gets no menu without a click, so it can be closed.
    act(Step::Run("keep-menu"), FAILED),
    see(See::Menu, ""),
    act(Step::RightClick, FAILED),
    see(See::Menu, "a.needy, a.ask"),
    act(Step::CloseMenu, FAILED),
    see(See::Menu, ""),
    act(Step::Run("keep-menu"), FAILED),
    act(Step::Run("deselect"), "done"),
    // Dialogs.
    act(Step::Run("call-dialogs"), FAILED),
    see(See::Dialog, ""),
    act(Step::Run("ask"), "requested"),
    see(See::Dialog, "Crashy asks: Go on, Crash too"),
    act(Step::Button(0), "the button Some(0)"),
    act(Step::Run("ask"), "requested"),
    act(Step::Run("save-file"), "requested"),
    see(See::Dialog, "Crashy asks: Go on, Crash too"),
    act(Step::Nothing, "the button None"),
    see(See::Dialog, "Save a file: a_b.txt"),
    act(Step::NotShown("no window"), "no answer: no window"),
    act(Step::Run("open-file"), "requested"),
    act(Step::File("notes.txt"), r#"the file Some("notes.txt")"#),
    act(Step::Run("ask"), "requested"),
    act(
        Step::Button(7),
        "no answer: the shell gave an answer that does not fit the dialog",
    ),
    // Files that the user opens.
    act(
        Step::Idle,
        "no answer: the shell gave an answer that does not fit the dialog",
    ),
    see(See::Drawn, "true"),
    act(Step::Open("A file.TXT"), "opened A file.TXT"),
    see(See::Drawn, "true"),
    act(Step::Open("refused.txt"), "did not open refused.txt"),
    // The status line.
    act(Step::Run("status"), "done"),
    see(See::Status, "crashy is well"),
    act(Step::Run("clear-status"), "done"),
    see(See::Status, ""),
    act(Step::Run("notify"), "done"),
    act(Step::Run("notify"), "done"),
    see(See::Notices, "1"),
    act(Step::Run("warn"), "done"),
    see(See::Notices, "2"),
    act(Step::Run("step-task"), NOT_FOUND),
    act(Step::Run("start-task"), "requested"),
    act(Step::Run("step-task"), "done"),
    see(See::Tasks, "A task: 1 of 2, Some(0.5), false"),
    act(Step::Cancel, "the task was cancelled: true"),
    see(See::Tasks, "A task: 1 of 2, Some(0.5), true"),
    act(Step::Run("end-task"), "done"),
    act(Step::Run("end-task"), NOT_FOUND),
    act(Step::Run("start-fixed-task"), "requested"),
    act(Step::Run("end-task"), "the task was cancelled: false"),
    see(See::Tasks, ""),
    // Panels and what they can do.
    act(Step::Run("offer-copy"), NOT_FOUND),
    act(Step::Run("offer-settings"), NOT_FOUND),
    act(Step::Run("offer-properties"), NOT_FOUND),
    act(Step::Run("offer-other"), NOT_FOUND),
    act(Step::Run("show-other"), NOT_FOUND),
    act(Step::Run("show-settings"), "done"),
    act(Step::Run("show-properties"), "done"),
    see(See::CanUndo("a.main"), "false"),
    act(Step::Run("offer"), "done"),
    see(See::CanUndo("a.main"), "true"),
    act(Step::Undo("a.main"), "Undo in a.main"),
    act(Step::Run("offer-nothing"), "done"),
    see(See::CanUndo("a.main"), "false"),
    see(See::Takes("Mod+F"), "false"),
    act(Step::Run("take-keys"), "done"),
    see(See::Takes("Mod+F"), "true"),
    see(See::Takes("Mod+G"), "false"),
    // The user needs it to leave the panel.
    see(See::Takes("F6"), "false"),
    act(Step::Run("modify"), NOT_FOUND),
    act(Step::Run("open-copy"), COPY),
    // The panels of a module share its state. The first click also moves the pointer from one to the other.
    act(Step::CallItself(COPY), "busy"),
    see(See::Drawn, "true"),
    act(Step::Idle, "busy"),
    see(See::Drawn, "false"),
    act(Step::CallItself(COPY), "busy"),
    see(See::Drawn, "true"),
    see(See::Title(COPY), "Copy, false"),
    act(Step::Run("offer-copy"), "done"),
    see(See::CanUndo(COPY), "true"),
    act(Step::Run("modify"), "done"),
    see(See::Title(COPY), "Changed, true"),
    act(Step::Save(COPY), "saved a.copies#1"),
    see(See::Title(COPY), "Saved, false"),
    act(Step::Run("reload"), "done"),
    see(See::Title(COPY), "Copy, false"),
    act(Step::Run("open-copy"), "a.copies#2"),
    act(Step::Close(COPY), "closed a.copies#1"),
    act(Step::Run("open-copy"), COPY),
    act(Step::Close(COPY), "closed a.copies#1"),
    act(Step::Run("show-copy"), NOT_FOUND),
    act(Step::Run("close-copy"), NOT_FOUND),
    act(Step::Run("open-copy"), COPY),
    act(Step::Run("close-copy"), "closed a.copies#1"),
    act(Step::Run("modify"), NOT_FOUND),
    act(Step::Run("animate"), NOT_FOUND),
    see(See::Drawn, "true"),
    act(Step::Idle, NOT_FOUND),
    see(See::Drawn, "true"),
    act(Step::Close("a.main"), NOT_FOUND),
    act(Step::Exit, "the shell closes"),
];
