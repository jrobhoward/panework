# Tests of modules

A module can be built and tested without the shell. It depends on `panework` only, and its tests run with
`cargo test` in its own directory. Four kinds of test are in use. Each finds something that the others can't.

| Kind | What it runs | What it finds | Where |
|---|---|---|---|
| Unit | Functions of the module | Mistakes in what it calculates, reads and writes | `modules/<name>/src/*_tests.rs` |
| Panel | One module in the harness of the SDK | Mistakes in what the user sees and does, in the manifest, and in how the module deals with the shell and with other modules | `modules/<name>/src/panel_tests.rs` |
| Several modules | The real shell without a window, with built libraries | Modules that don't fit together, and libraries that don't load | `crates/pw-host/tests` |
| By hand | The shell in a window | How it looks, input methods, several monitors | The list in `LINUX.md` |

Most tests of a module should be of the first two kinds. They need no built library and take well under a second.

## Tests of panels

The harness is `panework::testing`. It comes with a feature that is only turned on for tests, so nothing of it is in
the library:

```toml
[dev-dependencies]
panework = { path = "../../crates/panework", version = "0.1.0", features = ["testing"] }
```

```rust
#[test]
fn search____part_of_a_text____finds_the_note() {
    let mut test = Harness::<Search>::new(include_str!("../module.json"));
    test.serve("notes.store", |request| {
        request.answer(LIST, |()| Ok(notes()));
    });

    let mut panel = test.panel("search.results");
    panel.click("Search the notes");
    panel.type_text("milk");

    assert!(panel.shows("1 of 3 notes"));
}
```

- **The manifest is the real one.** A service that is missing in `requires` is refused, as the shell would do.
- **Widgets are found by their text.** If a text is not there, is hidden or is there twice, the test fails and lists
  what the panel shows. Only the plot of a chart, which has no text of its own, needs places.
- **The test plays all others.** It answers for services of other modules, at once with `serve`, or later with
  `requests` and `answer`. It answers dialogs, selects things and drops them on panels. With `call` and `request`, it
  uses a service of the module, as the module that `set_caller` names.
- **Menus** open with `right_click`. `menu` lists the commands in it, but only those of the module itself, and `choose`
  runs one.
- **Settings and saved data** go in with `Harness::restore` and come out with `save`. A settings page is a panel like
  any other.
- **Files** that the user opens come with `Harness::open_file`. It returns the reason of a module that refuses one.
- **Properties.** After `Harness::select`, `properties_pages` lists the pages that the module has for that. A test opens
  them like a panel too.
- **The pointer** stays where it was last. `leave` moves it out of the panel.
- **Touch screens.** `long_touch` stands for a right click there. `pinch_at` moves two fingers apart or together.
- **Threads.** `wait_until` goes on until something is there, for at most 30 seconds. It tells the module only if a
  thread has called `Waker::wake`, so a test finds out if that is missing.
- **Old content.** A panel is drawn only for a reason, as in the shell. `check_current` draws it once more without one,
  and fails if the panel shows something else then.

The rustdoc of `panework::testing` has all functions.

### Why the harness can be trusted

What modules may do is decided in the crate `pw-rules`, which the shell and the harness both use. For the rest,
such as the reasons to draw a panel, `modules/crashy/src/steps.rs` has a list of steps with what should come of each. A
test of `crashy` runs it with the harness, and a test of `pw-host` runs it with the shell. A new rule for modules
needs a step there.

### What it can't tell

- How a panel looks. Colors, lines and overlaps are not checked.
- Anything drawn with the GPU. `Host::canvas` is refused, as with `--renderer opengl`.
- Whether the library loads, and whether real modules understand each other. What `serve` answers is only what the
  author of the test expects of the other module.
- How fast a panel is. `cargo xtask measure` does that with a release build.

## An app with its modules in one repository

The modules in this repository are not in the shell's workspace, to prove that they need nothing from it. Most are in
one workspace of their own, in `modules/`. There, `cargo test --workspace` runs the tests of all of them, and
`cargo build --workspace` makes their libraries, which don't have the harness in them. An app can do the same.

All modules in a workspace have to use the same egui version. The features `egui-035` and `egui-038` exclude each other,
and Cargo turns on both if members need different ones. A module on another version needs a workspace of its own.

`pw-testing`, which loads built modules into the shell without a window, finds them by their place in this
repository. So other repositories can't use it yet.
