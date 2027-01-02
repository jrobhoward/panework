# Prototype plan: a modular Rust GUI shell (rustbridge + egui)

Name: **panework**. Until 2027-01-01 it was modshell. Written 2026-12-29.

## 1. Goal

A small desktop shell, in the spirit of the NetBeans Platform, that gains its features from
separately compiled modules. It must run on macOS, Linux and Windows.

The prototype answers one question: **can independently built native Rust modules contribute
real, interactive UI to a shared shell, without sharing a Rust ABI or an egui version?**

From phase 10 on, a second question follows: **is the shell good enough for a real application?** A data historian is
the test: charts, tables and alarms for measurements over time.

### Success criteria

1. The shell binary contains no feature code. Menus and panels come from module manifests.
2. Two modules built with *different egui versions* show docked panels side by side.
3. Text fields in module panels work: typing, selection, clipboard, Tab and IME.
4. One module calls a service provided by another, without either linking to the other.
5. A module's code isn't loaded until something needs it.
6. A panic in one module's panel leaves the shell and the other modules running.
7. A typical module panel costs under 2 ms per frame at p99 in a release build.
8. All of the above holds on macOS, Linux (X11 and Wayland) and Windows.

### Non-goals

- Unloading or hot-reloading modules. Changing modules means restarting the shell.
- Sandboxing. Modules are trusted native code.
- A module marketplace, auto-update or installer. Section 9 has updates as a low priority.
- Native-looking widgets.
- Modules written in other languages. The wire format shouldn't rule this out, but nothing tests it.

GPU rendering inside module panels was a non-goal up to phase 5. Phase 8 added it.

## 2. What is already verified

A throwaway headless spike (source in `spike/`, run commands in `CLAUDE.md`) was run on macOS (Apple Silicon, rustc 1.101, release build). The host
used **egui 0.38.1** and `rustbridge-consumer` 3.2. The module used **egui 0.35.0** and
`rustbridge` 3.2. No rustbridge changes were needed.

| Checked | Result |
|---|---|
| Module runs its own egui and returns meshes through `call_raw` | Works |
| Host turns those meshes and textures into its own egui shapes | Works (types and mesh validity checked; **not looked at on screen**) |
| Click to focus a module text field, then type `héllo` | Works |
| Module calls the host mid-frame, and the host calls a second module | Works |
| Panic inside a module | Contained. That module becomes `Failed`; the other stays `Active` |
| Frame cost, panel with about 200 labels | Module p50 0.18 ms, p99 0.33 ms; p50 0.22 ms including host conversion |
| Payload | About 120 KB per frame; 380 KB on the first frame (font texture) |
| First frame | About 12 ms (font setup) |
| Loading one module | 130-160 ms (one run each) |
| Module library size | 6.4 MB |

**Not verified:** a real window, Linux, Windows, IME, clipboard, accessibility, HiDPI changes, and
loading through a `.rbp` bundle. Phases 1 to 5 cover these.

### Facts about rustbridge 3.2 that shape the design

- `NativePlugin::call_raw(message_id, &[u8])` is **synchronous and runs on the caller's thread**, so
  it suits per-frame drawing. JSON `call` goes through the async `Plugin` trait: use it for
  background work, not frames.
- `register_binary_handler` takes a plain `fn` pointer, not a closure. Per-module UI state therefore
  lives in a `thread_local!` in the module.
- The only host callback is for logging. The host's function table can be sent as the first
  `call_raw` message, so **no fork or upstream change is required**.
- `BundleLoader` can read a bundle's files without loading its library. That allows lazy activation.
- A module that has panicked stays `Failed` and refuses further calls.
- rustbridge advises against unloading, which matches the non-goal above.

## 3. Architecture

```
+------------------------- shell (eframe, egui 0.38) -------------------------+
|  Module catalogue     Service registry     Menus / commands    egui_dock     |
|  (reads module.json)  (name -> module)     (from manifests)    (panel tabs)  |
|                                 |                                            |
|                     UI bridge: input -> bytes, bytes -> meshes               |
+---------------------------------|--------------------------------------------+
                C ABI: rustbridge call_raw + HostApi function table
          +-----------------------+------------------------+
          |                                                |
  notes module (egui 0.38)                      search module (egui 0.35)
  owns its egui::Context                        owns its egui::Context
  provides "notes.store/v1"                     requires "notes.store/v1"
```

**Rule: no egui type crosses the boundary.** Only bytes defined in `pw-abi` do.

### Decisions

| Topic | Decision | Reason |
|---|---|---|
| Module UI | Module tessellates its own egui output; the host paints the meshes | Independent of Rust ABI and egui version; proven in the spike |
| Encoding | `postcard` for structure, raw bytes for vertices and pixels | Fast enough in the spike |
| Host calls | `#[repr(C)]` function table with `size` and `abi` fields | Can grow without breaking old modules |
| Returning data from host calls | Host writes into a caller-supplied "sink" callback | Memory is never freed by the wrong allocator |
| Threading | Frames and `HostApi` calls on the UI thread only, except `request_repaint` | Simplest rule that is safe |
| Docking | `egui_dock` 0.23 | Uses egui 0.38, updated December 2026 |
| Manifest | `module.json`, embedded with `rustbridge bundle create --schema` | Gets a checksum in the bundle manifest with no rustbridge change |
| Dependency on rustbridge | crates.io release, no fork | Keep reusable improvements upstream |

## 4. Workspace

```
panework/
  Cargo.toml                  workspace
  crates/
    pw-abi/                   wire types, HostApi, message IDs; no egui dependency
    pw-fonts/                 the bundled fonts, as bytes; no egui dependency
    pw-markdown/              draws texts in Markdown, for the shell and the SDK, on two egui versions
    pw-manifest/              module.json types, validation, dependency resolution
    pw-rules/                 what the shell allows its modules, also for tests of modules; no egui dependency
    pw-service/               describes services with types, for the SDK and `libs/`; no egui dependency
    panework/                 what module authors use; wraps ABI, rustbridge and egui
    pw-host/                  catalogue, loader, services, UI bridge (library)
    pw-testing/               helpers for tests that load real modules
    pw-shell/                 the eframe binary; thin
  libs/                       for modules only; the shell knows nothing of them. Excluded like the modules
    cluster-data/             what the modules for a cluster of bulkhead say to each other, as bytes
    historian-data/           what the modules of the historian say to each other, as bytes
    historian-postgres/       reads the values of the historian from Postgres
    notes-data/               what `notes` says to other modules, as JSON
    postgres-testing/         a Postgres server of their own for tests
  modules/                    a workspace of its own. Three modules are outside of that too, see their comments
    notes/                    egui 0.38
    search/                   egui 0.35
    scene/                    draws in 3D, with another wgpu version than the shell
    crashy/                   panics on demand
    tags/                     the tags of the historian, as a tree
    alarms/                   the alarms of the historian, as a list
    trend/                    charts of the values of the historian
    table/                    the values of a chart as numbers, and as CSV files
    source/                   the values of the historian, on a thread of its own; no panel
    cluster/                  the connections to the nodes of a cluster of bulkhead; no panel
    topology/                 shows the nodes of a cluster of bulkhead, and switches the primary over
  programs/                   names and icons of programs built on the shell, such as the historian
  xtask/                      builds and bundles modules, runs the shell
  scripts/                    a cluster of bulkhead on this computer, for trials
  spike/                      headless proof of concept; its own workspace, excluded here
```

Modules sit outside the workspace on purpose. This proves they build independently and stops Cargo
from unifying their dependencies with the shell's. Most share a workspace with each other, so that egui is compiled once
for all of them.

`panework` must support two egui versions. For the prototype, use Cargo features (`egui-035`,
`egui-038`) with renamed dependencies, and keep the version-specific code in one small file each.

## 5. The contract

### 5.1 `module.json`

```json
{
  "manifest_version": 1,
  "id": "com.example.search",
  "version": "0.1.0",
  "abi": 2,
  "requires": [{ "service": "notes.store", "version": "^1.0" }],
  "provides": [{ "service": "search.query", "version": "1.0.0" }],
  "contributes": {
    "commands": [
      { "id": "search.open", "title": "Search notes", "panel": "search.results", "shortcut": "Mod+Shift+F" }
    ],
    "menus": [{ "path": "Edit/Search notes", "command": "search.open" }],
    "context_menus": [{ "kind": "notes.note", "command": "search.open" }],
    "panels": [{ "id": "search.results", "title": "Search", "dock": "bottom", "open": false }],
    "settings": [{ "id": "search.settings", "title": "Search" }],
    "properties": [{ "id": "search.note", "kind": "notes.note", "title": "Found" }],
    "docs": [{ "title": "Searching notes", "file": "search.md" }],
    "files": [{ "title": "Results of a search", "extensions": ["found"] }]
  }
}
```

Rules:

- IDs are unique across modules. A duplicate rejects the later module, with a visible error.
- A missing or cyclic `requires` disables the module and shows why. It never stops the shell.
- Requesting a service activates its provider.
- Using a command or a visible panel activates its module. There is no list of activation events: it
  would only repeat what `contributes` says.
- A command can name a `panel` of its module. The shell shows it, with the keyboard focus.
- A command can name the kind of item that it `needs`, such as `notes.note`. Unless one is selected, its menu
  items are disabled and modules that run it get an error.
- A command can have a `shortcut`, which works wherever the keyboard focus is. `Mod` is Command on macOS and Ctrl
  elsewhere. It is `Mod+` or `Mod+Shift+` with a letter, `Mod+` with a digit, or one of `F1` to `F12`, also with `Mod+`
  and `Shift+`. Anything else makes the manifest invalid. Alt is left out, since AltGr types characters on many
  keyboards, and is Ctrl and Alt on Windows.
- Some shortcuts can't be had. Text fields need the letters A, C, H, K, U, V, W, X, Y and Z, with and without Shift. The
  shell or the system needs `Mod+O`, `Mod+Q`, `Mod+F4`, `Mod+0`, `Mod+Shift+P`, `F11`, and `F1`, `F6` and `F10` with and without Shift. The
  standard commands of section 5.6 need `Mod+S`, `Mod+Shift+S` and `Mod+F`. If two commands want the same one, the first keeps it, unless
  the user chooses the other one in `Tools/Modules…`. In all these cases the command works without a shortcut, and the Problems menu says why.
- The shell takes shortcuts out of the input before a panel sees it. While the shell asks whether to save, they do
  nothing. Holding the keys down runs the command once.
- `context_menus` puts commands of the module into the menu for a kind of item, which can belong to another module. The
  entry has the title of the command. A shell that does not know the list ignores it. Section 5.6 says how such a menu
  opens.
- `dock` is `center` (the default), `left`, `right` or `bottom`. `open` says whether the panel is open
  when the shell starts, which loads the module; the default is no. The View menu lists all panels that exist once.
- `"many": true` says that a panel can be open several times. Its module opens the copies, for example when it runs a
  command. So such a panel can't be `open` from the start, no command can name it as its `panel`, and the View menu
  leaves it out. The IDs of copies are those of the panel with a number, such as `trend.chart#2`.
- `settings` are pages in the shell's Options window. The module draws a page like a panel, with the ID of the page. No
  panel can have the same ID. A shell that does not know the list ignores it.
- `properties` are pages for a kind of item, which can belong to another module. The shell shows them while such an item
  is selected (section 5.9). They are drawn like `settings`, and the same rules hold for their IDs.
- `docs` are texts in Markdown that explain the module to the user. Each is a file in the bundle, added with `--schema`
  like `module.json`, and has at most 100,000 bytes. In the source, they are in the module's directory `docs/`, where
  `cargo xtask bundle` finds them. The shell shows them without loading the module. An older shell ignores the list.
- `files` are the kinds of files that the module opens, by what their names end with after a dot. `*` stands for all files.
  If several modules open a file, one that names the kind goes before one that opens all, and otherwise the one that is
  found first. An older shell ignores the list.
- `"start": true` loads the module after the first frame of the shell, without anybody using it. This is for modules
  that watch something, such as a connection, and tell the user when it changes. The default is no. An older shell
  ignores it, and loads the module when it is first used.
- A module can only call services that are in its `requires`. That is what makes sure that there is a
  provider, in a version that fits. Commands need no entry: any module can run any command.
- IDs that differ only in case count as the same, because of file names on macOS and Windows.
- A service has one provider. A second module that provides it is a duplicate.
- The shell provides services too. Their names start with `shell.`, and no module can provide one with such a name. A
  module lists them in `requires` like any other. A shell without the service, or with an older version of it, refuses
  the module and says why.
- Ignore unknown fields, so the format can grow.

### 5.2 Messages (host to module, through `call_raw`)

| ID | Name | Request | Response |
|---|---|---|---|
| 1 | `ATTACH` | `HostApi` bytes | empty |
| 2 | `FRAME` | `FrameIn` | `FrameOut` |
| 3 | `SERVICE` | `{ caller, service, method, payload }`, where `caller` is the ID of a module | bytes |
| 4 | `COMMAND` | `{ command_id }` | empty |
| 5 | `SAVE_STATE` | empty | bytes |
| 6 | `RESTORE_STATE` | bytes | empty |
| 7 | `SERVICE_CHANGED` | `{ service }` | empty. Older modules may not know it |
| 8 | `SELECTION_CHANGED` | `{ items: [{ kind, data }] }` | empty. Older modules may not know it |
| 9 | `DRAG` | `{ pos, kinds, dropped }`, right before the `FRAME` of the panel under the pointer | empty. Older modules may not know it |
| 10 | `DRAG_ENDED` | `{ accepted }` | empty |
| 11 | `SAVE_PANEL` | `{ panel_id }`, for a panel that is marked as modified | empty, or an error for the user |
| 12 | `PANEL_CLOSED` | `{ panel_id }`, for a copy | empty |
| 13 | `CLOSING` | empty | empty. Older modules may not know it |
| 14 | `REQUEST` | `{ id, call }`, where `call` is what `SERVICE` gets | empty. The answer comes through `answer`. Older modules may not know it |
| 15 | `ANSWER` | `{ id, result }`: the bytes of the service, or why there are none | empty |
| 16 | `WOKEN` | empty | empty. Older modules may not know it |
| 17 | `STANDARD_COMMAND` | `{ panel_id, command }`, for a panel that offers the command | empty |
| 18 | `OPEN_FILE` | `{ path }`, for a kind of file in the manifest | `{ refused }`, which can have a reason for the user |

### 5.3 Host function table (module to host)

```rust
pub type Sink = unsafe extern "C" fn(sink_ctx: *mut c_void, data: *const u8, len: usize);

#[repr(C)]
#[derive(Clone, Copy)]
pub struct HostApi {
    pub size: u32,          // size_of::<HostApi>() on the host
    pub abi: u32,           // breaking-change number
    pub ctx: *mut c_void,   // identifies the calling module; valid until process exit
    pub call_service: unsafe extern "C" fn(
        ctx: *mut c_void, request: *const u8, len: usize, sink: Sink, sink_ctx: *mut c_void,
    ) -> i32,
    pub run_command: unsafe extern "C" fn(ctx: *mut c_void, id: *const u8, len: usize) -> i32,
    pub request_repaint: unsafe extern "C" fn(ctx: *mut c_void), // any thread
    pub service_changed: unsafe extern "C" fn(ctx: *mut c_void, service: *const u8, len: usize) -> i32,
    pub set_selection: unsafe extern "C" fn(ctx: *mut c_void, selection: *const u8, len: usize) -> i32,
    pub start_drag: unsafe extern "C" fn(ctx: *mut c_void, drag: *const u8, len: usize) -> i32,
    pub accept_drop: unsafe extern "C" fn(ctx: *mut c_void) -> i32,
    pub canvas: unsafe extern "C" fn(
        ctx: *mut c_void, id: u64, width: u32, height: u32, canvas: *mut Canvas,
    ) -> i32,
    pub open_panel: unsafe extern "C" fn(
        ctx: *mut c_void, id: *const u8, len: usize, sink: Sink, sink_ctx: *mut c_void,
    ) -> i32,
    pub show_panel: unsafe extern "C" fn(ctx: *mut c_void, id: *const u8, len: usize) -> i32,
    pub set_panel: unsafe extern "C" fn(ctx: *mut c_void, state: *const u8, len: usize) -> i32,
    pub request_service: unsafe extern "C" fn(
        ctx: *mut c_void, request: *const u8, len: usize, id: *mut u64,
    ) -> i32,
    pub answer: unsafe extern "C" fn(ctx: *mut c_void, answer: *const u8, len: usize) -> i32,
    // Only ever append new functions here.
}
```

- Read it with `ptr::read_unaligned`, after checking the received length, `size` and `abi`.
- `on_start` runs before `ATTACH`, so modules can't call the host from `on_start`.
- Every host function wraps its body in `catch_unwind`. A panic that reaches an `extern "C"`
  boundary aborts the process.
- Return codes: `0` ok, `1` not found, `2` busy (re-entrant), `3` wrong thread, `4` provider failed,
  `5` internal error, `6` not selected (the command needs something else to be selected), `7` unavailable
  on this system or renderer.

### 5.4 Frame types

```rust
struct FrameIn {
    panel_id: String, size: [f32; 2], pixels_per_point: f32, time: f64,
    focused: bool, dark_mode: bool, modifiers: u8, max_texture_side: u32,
    events: Vec<UiEvent>,             // each encoded on its own
}
enum UiEvent { // positions relative to the panel's top-left corner
    PointerMoved([f32; 2]), PointerGone,
    PointerButton { pos: [f32; 2], button: u8, pressed: bool, modifiers: u8 },
    Scroll { delta: [f32; 2], unit: u8, modifiers: u8, phase: u8, source: u8 },
    // Keys by name, not number. The second is the one in the same place on an English keyboard.
    Key { key: String, pressed: bool, repeat: bool, modifiers: u8, physical: Option<String> },
    Text(String), Copy, Cut, Paste(String),
    ImePreedit { text: String, active: Option<[u32; 2]> }, ImeCommit(String),
    Touch { device: u64, id: u64, phase: u8, pos: [f32; 2], force: Option<f32> },
    Zoom(f32), Rotate(f32), // of a touchpad
}
struct FrameOut {
    textures_set: Vec<TexturePatch>,  // id, optional position, size, options, RGBA bytes
    textures_free: Vec<u64>,
    primitives: Vec<Primitive>,       // clip rect, texture id, 4-byte indices, 20-byte vertices
    cursor: u8, ime: Option<ImeArea>, // rect, cursor, purpose, and whether to break off
    repaint_after_ms: Option<u64>,    // None = no repaint needed
    outputs: Vec<UiOutput>,           // each encoded on its own
}
enum UiOutput { CopyText(String), OpenUrl(String), TakeKeys(Vec<String>) } // the last one of each kind counts
```

**What can be added without another `abi`.** `postcard` does not say which field is which, so the format has places for
growth:

- Kinds of `UiEvent` and `UiOutput`. Each is a byte string in its list, and the receiver leaves out those that it can't
  read. So a new module works in an old shell too, without the new kind.
- Messages with a new ID, and functions at the end of `HostApi`. A module that was built with such a function refuses an
  older shell.
- Fields at the end of a message to a module, and of one event. Older modules ignore the bytes after those that they
  know. It does not work in the other direction: a module that was built with the new field can't read what an older
  shell sends. So a function at the end of `HostApi` has to come with it, for the module to refuse that shell. A new
  field can't be added in the middle, or to a struct that is in the middle of another.

What a module sends otherwise has to fill its bytes exactly.

**Touch screens.** A finger belongs to the panel in which it was put down, until it is lifted. Two fingers can be in two
panels. The first finger on the screen is also the pointer, so that modules need nothing for a tap or for dragging. egui
makes zooming and turning out of two fingers itself. A touchpad sends `Zoom` and `Rotate` instead, and only on macOS:
winit 0.30 has no such events on the other systems.

Vertex layout, little-endian: `x, y, u, v` as `f32`, then premultiplied `r, g, b, a` as `u8`. Build it
field by field. Don't copy epaint's struct memory, because its layout can differ by feature.

### 5.5 Calls between modules, and state

- Services and commands run at once, on the UI thread, inside the call that asked for them. The host
  marks each module as busy while a message to it is running, and refuses others with `busy`. So a module
  can't run its own commands.
- Commands have no arguments. To open a note, `search` first calls `notes.store/select`, then runs
  `notes.show`, whose manifest entry names the panel to show.
- The host holds no lock or borrow while it calls a module.
- Between frames of a module, the host shows its last meshes again. So a texture that a module frees is
  kept until that panel draws the next time.
- A module reports a change of its service with `service_changed`. After the frame, the host sends
  `SERVICE_CHANGED` once to each loaded module that requires it. What changes in response is passed on after
  the next frame.
- There is one selection for the whole shell. After the frame, the host sends `SELECTION_CHANGED` to every
  loaded module except the one that made it. A module that is loaded later gets it then.
- Before a command that needs a selected item, its module is told the selection at once if it has changed.
  Otherwise a module that selects something and runs a command in one go could have the wrong item deleted.
  The module is told again after the frame.
- Selecting the same again does nothing. A module can clear only its own selection, so one with nothing
  selected does not undo that of another. The selection is cleared if its module fails.
- A module can start a drag only while one of its panels is drawn. In each frame, the panel under the pointer
  is told the kinds, and its module calls `accept_drop` if it wants them. When the user lets go over a panel
  that accepts, it gets the items in the next frame, so a quick movement can't miss it.
- Items of the kinds `text` and `file` belong to no module. Any module can offer and accept them. A `file` is
  a path, and the module reads it itself.
- The provider of a service learns which module calls. The caller does not say that itself: the shell takes the ID from
  the manifest. It is meant for logs and the like, and nothing checks whether the manifest is right.
- `open_panel` returns the ID of the new copy, with the smallest number that is free. A module that still has something
  under this ID drops it. 100 copies of a panel can be open. `show_panel` and `set_panel` work only for the module's own
  panels, and only for copies that are open.
- `set_panel` takes `{ panel_id, title, modified }`. An empty title stands for the one in the manifest. A panel that is
  modified has a mark on its tab. The layout keeps the titles, so a tab has one before its module is loaded.
- Before a modified copy closes, or the shell while any panel is modified, the shell asks the user. For "save", it sends
  `SAVE_PANEL` and waits until the module takes the mark away, which can be in a later frame. After an error, the
  question stays, with the reason. If the module fails, nothing is left to save, and nothing closes by itself.
- A panel that exists once closes without a question, since its content is still there when it is shown again.
- `PANEL_CLOSED` comes when a copy is closed for good, not when the shell closes. It loads the module if needed, so that
  the copy disappears from its saved state too.
- Unsaved changes don't belong in the saved state, since the user can still decide against them. When the shell closes,
  `CLOSING` comes after the last `SAVE_STATE`.
- `request_service` is for what takes a while. It returns the ID of the request at once. After the frame, the provider
  gets `REQUEST`, and calls `answer` right then or at any later time. The caller gets `ANSWER` after the frame in which
  that happened. So neither of them can be `busy`.
- Each request is answered once. If the provider fails, the caller gets an error with the reason. If the caller fails,
  the answer is dropped. 1000 requests of a module can wait. When the shell closes, open requests get no answer.
- After `request_repaint`, a module gets `WOKEN`, also if none of its panels can be seen. That is how a thread hands
  over what it has done: it keeps the result, asks for a repaint, and the module picks it up on the UI thread. So
  `request_repaint` stays the only function for other threads. A module with `"start": true` gets `WOKEN` once after it
  was loaded, since it needs a call to do anything.
- Requests, answers and changes are passed on after each frame, and also while the window is minimized.
- `shell.dialogs` is a service of the shell. Section 5.6 has its methods. It is called with `request_service`, since the
  user needs time. `call_service` is refused.
- `RESTORE_STATE` comes right after `ATTACH`, if something was saved. `SAVE_STATE` comes 30 seconds after
  the user did something, and when the shell closes. An empty state changes nothing.
- State that a module refuses, or that makes it panic, is moved to another file name and reported. A
  module that failed keeps the state from before.
- The layout is saved in a format of its own, not in that of `egui_dock`, which can panic on a damaged
  file.

### 5.6 Services of the shell

`shell.dialogs`, version 1.0. Requests and answers are encoded with `postcard`, like messages. `None` means that the user
closed the dialog without a choice.

| Method | Request | Answer |
|---|---|---|
| `ask` | `{ title, text, buttons }`, with 1 to 5 buttons | `Option<u32>`, the index of a button |
| `open_file` | `{ title, filters: [{ name, extensions }] }` | `Option<String>`, an absolute path |
| `save_file` | `{ title, file_name, filters }` | `Option<String>`, an absolute path |

- The shell draws questions itself, as small windows that name the module. Dialogs for files are those of the system. The
  module reads or writes the file.
- Nothing waits for a dialog. All panels go on meanwhile, also that of the module.
- A module has at most one dialog on the screen. Others wait until that is answered.
- If a module fails, its dialogs vanish. The system's dialog can only be closed on Linux, with `ashpd`. On macOS and
  Windows, `rfd` shows it, which has no way to close it. What the user chooses there is ignored then.
- A question takes the keyboard focus only if no panel of another module has it, so that nobody clicks a button by
  accident while typing. F6 leads to it after the last panel. Afterwards, the panel from before has the focus again.

`shell.status`, version 1.0:

| Method | Called with | Request | Answer |
|---|---|---|---|
| `set_text` | `call_service` | `String`, empty to clear it | none |
| `notify` | `call_service` | `{ level: Info or Warning, text }` | none |
| `start_task` | `request_service` | `{ title, can_cancel }` | `bool`: whether the user cancelled it |
| `update_task` | `call_service` | `{ id, text, progress: Option<f32> }` | none |
| `end_task` | `call_service` | `u64`, the ID of the task | none |

- The ID of a task is the one of the request that started it. The shell notes a task at once, so the module can say how
  far it is in the same frame.
- Modules share the text of the status line. The last one wins. A module can only clear its own.
- A click on Cancel only tells the module, with the answer to `start_task`. The shell can't stop its thread. The task
  stays, marked as "Cancelling…", until the module calls `end_task`.
- The status bar is always there, so that panels don't change their size. It shows the oldest task, and a menu lists all
  if there are several. Nothing in it moves by itself, so the shell stays idle if nothing is new.
- A notification for information goes away after 8 seconds, unless the pointer rests on one. A warning stays until it is
  closed. Each names its module. At most 4 are shown, and the others follow.
- If a module fails, its text and its tasks vanish. Its notifications stay, since they tell of something that happened.
- The shell uses notifications too, for example if a panel could not be saved. They name the module of the panel.
- A module can have 20 tasks and 20 notifications. Texts are cut to a fixed length, and only notifications can have
  several lines.

`shell.commands`, version 1.2, for commands that many panels have:

| Method | Called with | Request | Answer |
|---|---|---|---|
| `set_available` | `call_service` | `{ panel_id, commands: [Undo, Redo, Find or SaveAs] }` | none |
| `close_panel` | `call_service` | `{ panel_id }` | none |

- The shell has the menu items `File/Save`, `File/Save as…`, `Edit/Undo`, `Edit/Redo` and `Edit/Find`, with the keys
  `Mod+S`, `Mod+Shift+S`, `Mod+Z`, `Mod+Shift+Z` or `Mod+Y`, and `Mod+F`. A panel does what they stand for.
- `SaveAs` came with version 1.1, and `close_panel` with 1.2. A module that uses them has to ask for that version.
- `close_panel` closes the tab of a panel after the frame, as if the user had done that. So the shell asks first if there
  are changes. Commands such as `:q` of Vim need it.
- A panel says with `set_available` which of them it can do at the moment. The message `STANDARD_COMMAND` then has it do
  one. Save needs no such call: a panel can be saved if it is marked as modified, with the message from phase 10.
- Keys go only to the panel with the keyboard focus. If it does not offer the command, it gets the keys like all others.
  So text fields can undo in modules that know nothing of this.
- A menu takes the focus. Its items are for the panel that had it last, unless that was closed or is behind another tab.
  The panel then gets the focus back.
- Holding the keys down repeats Undo and Redo, but not the others.
- If a panel can't be saved, a notification says why.

`shell.menus`, version 1.0, for the menu that a right click or a long touch opens:

| Method | Called with | Request | Answer |
|---|---|---|---|
| `show` | `call_service` | empty | none |

- The menu is for what is selected. A module first selects the item under the pointer, and then calls `show`. The menu
  has the commands that the `context_menus` of all manifests list for the kinds of the selected items: those of this
  module first, then those of the others, with a line between modules. At the end is "Properties", if a module has a
  page for that (section 5.9). If there is nothing of all this, no menu opens.
- The shell draws it, at the pointer and above all panels, so it can reach beyond the panel. An item whose command can't
  run at the moment is disabled, as in the other menus.
- `show` is refused if no panel of the module is being drawn, if the user has not pressed or released a button of the
  mouse in that panel in this frame, or if the selection comes from another module. So a module that asks in every frame
  can't keep a menu open that the user wants to close.
- The menu closes if something else is selected, since its commands would be for that. It also closes if the module of
  the panel fails.

Text fields have a menu of the shell too, with Cut, Copy, Paste and Select all. It opens after a right click if the
pointer shows that there is text, and the cursor is in a text field afterwards. The same is in the menu Edit. The shell
gives the panel the keyboard back, and then sends it the events that the keys would cause. Cut, Paste and Select all are
disabled if the cursor is in no text field. Copy is not, since a text that can't be changed can be selected too, and the
shell does not know that.

### 5.7 Menus and commands without the mouse

- F10 opens the first menu, and closes it again. Left and Right lead to the next menu, Down and Up through its items, and
  Right into a submenu. Enter chooses, and Escape closes.
- Shift+F10 and the Menu key open the menu for what is selected (section 5.6), if the module of the panel with the
  keyboard made the selection. It opens in the corner of the panel. The same keys and F10 close it again. Another
  shortcut closes it and does what it stands for.
- `Mod+Shift+P` or `Help/Find command…` opens a search. It lists the standard commands, the commands of all modules and
  the panels of the View menu, but only what can be used at the moment. A module needs nothing for this.
- Each word of the query has to be in the title of the command, or in the name of its menu. A command that is in no menu
  is found by the ID of its module instead. Titles that start with the word come first, then those with another word
  that starts with it. Case does not matter. The arrow keys select, and Enter runs.
- Menus and the search take the keyboard from the panel, but what is chosen is for that panel. Afterwards it has the
  keyboard again, unless the command leads elsewhere. After a click with the mouse in a menu, only standard commands do
  that.
- While the search is open, no shortcut works and no panel can take the keyboard. A question about closing ends it.

### 5.8 Options

- `Mod+Comma` or `Tools/Options…` opens a window with options. It lists a page of the shell, and the `settings` of all
  manifests. The search for commands finds the pages too.
- A page of a module is drawn like a panel, with the same messages and the same rules. Its module is loaded when the
  page is shown for the first time. If the module fails, the page says so, and the others go on.
- There is no OK, Apply or Cancel. A change counts at once, and the module keeps it in its saved state. If something
  has to be confirmed, the page has a button for it.
- A module opens its page with `show_panel` and the ID of the page. It can't open that of another module.
- A page has no title of its own, can't be marked as modified, and offers no standard commands. The module gets
  `NOT_FOUND` if it tries.
- Everything else can be used while the window is open, so that the user sees what a change does. Questions of modules
  appear above it.
- F6 leads from the last panel to the list of pages, then to the page of a module, and then to the shell. Escape closes
  the window, unless a page of a module has the keyboard: that gets all keys. The panel from before has the keyboard
  again.

### 5.9 Properties

- `View/Properties` is a panel of the shell itself. It can be moved, closed and minimized like any other, and is part of
  layouts. It opens at the right, and is there only if a module has a page with properties.
- It shows the page for what is selected. If several modules have one, or if items of several kinds are selected, the
  user chooses by the titles of the pages. The page of the module that has made the selection comes first. The shell
  says so if nothing is selected, or if no module has a page for it.
- A page of properties is drawn like one of the options, with the same messages and rules. The module knows the
  selection from `SELECTION_CHANGED`, or because it has made it. It decides what to do if several items are selected.
- The menu for what is selected (section 5.6) has the entry "Properties" if there is a page. A menu can consist of only
  that.
- A module opens the panel at its own page with `show_panel` and the ID of the page.

### 5.10 The program file

A program built on the shell consists of the shell, modules and a file `program.json` beside the shell. Another place
can be given with `--program`. `programs/historian` has an example. Without the file, the program is called panework.

```json
{
  "id": "historian",
  "name": "Historian",
  "version": "1.2",
  "about": "Shows the values of a plant.",
  "icon": "icon.png"
}
```

- `id` names the directory for the user's data, so that two programs don't share it. On Linux, it is also the ID of the
  application: the desktop takes the icon from the file `<id>.desktop`, if one is installed. It can have ASCII letters,
  digits, dots, hyphens and underscores.
- `name` is the title of the window. `Help/About` shows it too, with `version`, `about` and the icon, and lists the
  modules and the directory with the user's data.
- `icon` is a square PNG file with sides of at most 1024 pixels, found from the directory of the program file.
- Only `id` and `name` are needed. Unknown fields are ignored. A mistake in the file ends the program with a message,
  so that whoever ships it notices.

### 5.11 Links to web pages

- A module opens a page with egui's own `hyperlink` or `open_url`. The address is in `FrameOut`, and the browser of the
  system opens it. There is no web page inside panework.
- The host passes on only `http`, `https` and `mailto`. The system could start any program for other addresses.

### 5.12 Texts in Markdown

- `panework::markdown::show(ui, text)` draws a text, for example the documentation of a module. The text can be part of
  the library (`include_str!`), or made while the module runs. `trend` has the first one: `Help/Charts`.
- It is drawn on the module's side, like everything else in a panel. So the ABI, the host and the shell know nothing of
  it, and links take the way of 5.11.
- Lists and quotes can be nested 32 times. Each level takes more memory than the one before, and a line with 20,000 of
  them ended the program. A text with more is shown as it was written.
- The code is in the crate `pw-markdown`, which the shell uses too.
- It comes with a feature of the SDK. `markdown` is for egui 0.38, and `markdown-035` for egui 0.35. One name for both is
  not possible: a feature of Cargo can't depend on which other one is on.
- `egui_commonmark` draws it, in a version for each egui version. It is not part of the SDK's API, so that something else
  can take its place. An egui version can only be supported with Markdown once there is an `egui_commonmark` for it.
- Code has a font in which all characters have the same width, so that columns and drawings made of text line up. It is
  JetBrains Mono, in the variant without ligatures. Roboto Mono would look more like Roboto, but has no lines for boxes.
  The font makes each bundle 100 KB larger, and each loaded module needs 0.2 MB more memory (Linux, 20 modules at once).
  The times for a frame stayed the same.
- Three things are changed. The fonts have no characters for the button to copy code and for most icons of notes, so
  the SDK paints the former and uses a dot for the latter. Each text gets an ID of its own, since two with a table
  would clash.
- Nothing is loaded for a text, neither from the disk nor from the network. `egui_commonmark` could load images, but these
  features are off.

## 6. Risks and how to handle them

| Risk | Handling |
|---|---|
| **Keyboard focus.** The host's egui could use Tab, arrows or Escape itself | Make each panel one focusable host widget. Use `request_focus` on click and `set_focus_lock_filter` while focused. Send keys only to the focused panel |
| **IME.** Candidate window in the wrong place, or no composition | Copy the module's `ime` area into the host's output, shifted by the panel position. Only the focused panel gets IME events |
| **Re-entrancy.** Search calls Notes, which calls Search mid-frame: double borrow and panic | Host tracks modules on the call stack and returns `busy` |
| **Texture lifetime** | Keep a map per *(module, texture ID)*. Apply `set` before painting and drop freed textures after the frame |
| **Skipped frames.** egui can run several passes, or a tab can be hidden | Call `FRAME` at most once per host frame per visible panel, and only if there is a reason. **Never discard a `FrameOut`**: its texture patches are incremental |
| **Several panels in one module** | One `egui::Context` per panel for the prototype. Measure the font memory this costs |
| **Blurry text** | Snap the panel origin to whole physical pixels and pass the host's `pixels_per_point` |
| **Popups cut off** at the panel edge | Accept and document: only popups larger than the panel are cut off. The shell draws the menu for what is selected (`shell.menus`). A later overlay layer could fix the others |
| **Accessibility.** Module widgets are invisible to screen readers | Known gap, with low priority since 2027-01-01 (section 9). **Treat it as a blocker for a real product** |
| **Panics** | Show an error page in the tab. Build with `panic = "unwind"`: `abort` removes all isolation |
| **Hangs.** A slow module freezes the shell | Log frames over 8 ms with the module's name. Name panels that are often slow in the Problems menu. In-process code can't be interrupted safely |
| **Tokio threads per module** | Set `worker_threads` to 1 |
| **macOS signing** | A hardened, signed app may refuse libraries signed by another team. Check before distributing |

## 7. Phases

Each phase ends with something runnable. Stop and reassess if a gate fails.

### Phase 0: scaffold
- [x] Create the workspace, `pw-abi` and `xtask`.
- CI on macOS, Linux and Windows was planned here, and dropped on 2027-01-01: the project has no releases and no
  support. `cargo xtask check` runs the checks on one computer.
- [x] Open an empty shell window.
- [x] Turn off egui's `default_fonts` in the shell, and supply a font under an accepted licence:
      Roboto 2.138, Apache-2.0. The SDK gives modules the same font.

**Done when** the checks pass on all three systems with an empty shell window.

### Phase 1: one module in a real window (main risk)
- [x] `panework`: `ATTACH`, `FRAME`, the thread-local state and an author-facing trait. It began with
      `ui`. `command` came with phase 3, the rest with phase 4:
      ```rust
      pub trait UiModule: 'static {
          fn ui(&mut self, panel_id: &str, ui: &mut egui::Ui, host: &Host);
          fn command(&mut self, _id: &str, _host: &Host) {}
          fn serve(&mut self, _request: Request, _host: &Host) {}
          fn save_state(&mut self) -> Vec<u8> { Vec::new() }
          fn restore_state(&mut self, _state: &[u8]) -> Result<(), StateError> { Ok(()) }
      }
      ```
- [x] `pw-host`: load a library by path, convert input, paint meshes, manage textures.
- [x] Focus, keyboard, scrolling, clipboard, cursor icon and repaint requests.
- [x] `notes` module: a list and a multi-line text field.
- [x] A person tries the gate below on macOS: the project owner, 2026-12-29, one machine.
- [ ] The same on Linux and Windows.

**Gate:** on all three systems, a person can type, select, copy, paste and scroll in the panel, text is
sharp at 1x and 2x, and an idle window doesn't repaint continuously.

### Phase 2: two modules, two egui versions
- [x] `search` module on egui 0.35. It searches built-in sample notes until phase 4 adds services.
- [x] `egui_dock` layout with both panels; drag tabs and resize.
- [x] Focus moves correctly between shell and module widgets. F6 and Shift+F6 step through the panels
      and the shell, since a panel keeps Tab for itself.
- [x] A person tries the gate below on macOS: the project owner, 2026-12-29, one machine.
- [ ] The same on Linux and Windows.

**Gate:** both panels work together, and only the focused one receives keys.

### Phase 3: manifests and lazy loading
- [x] `pw-manifest`: parsing, validation, dependency ordering, clear errors.
- [x] `xtask bundle`: build a module and run `rustbridge bundle create` with
      `--schema module.json:module.json`.
- [x] Scan a `modules/` directory and read `schema/module.json` with `BundleLoader::read_file`,
      without loading any library.
- [x] Verify the manifest signature, then check `module.json` against its recorded checksum yourself:
      `read_file` does not do it. Signatures are checked only when the shell is given a trusted key.
- [x] Build menus and panel tabs from manifests; activate on first use.
- [x] `UiModule::command`, and tabs that can be closed and opened again from the View menu.
- [x] A person tries the gate below on macOS: the project owner, 2026-12-30, one machine.
- [ ] The same on Linux and Windows.

**Gate:** removing a bundle and restarting removes its menus and panels, with no shell change. A log
proves unused modules were never loaded.

### Phase 4: services
- [x] Service registry, `call_service`, version matching and the re-entrancy guard.
- [x] `notes` provides `notes.store` 1.0. `search` uses it and opens a result with `run_command`.
- [x] `crashy` module, the error page, and behaviour when a provider has failed.
- [x] Save and restore the dock layout and module state.
- [x] A person tries the gate below (macOS, 2026-12-30).

**Gate:** success criteria 4 and 6 pass, including a deliberate call cycle that returns `busy`.

### Phase 5: hardening and verdict
- [ ] IME test with Japanese input on all three systems, plus X11 and Wayland. Needs a person, and first
      a font with Japanese characters. Its licence can be OFL-1.1 (question 3).
- [ ] Move the window between monitors with different scaling. Needs a person. A change of scaling is
      covered by a test.
- [x] Measure frame time, memory per module and startup with 1, 5 and 20 modules (macOS only).
- [x] Accessibility investigation: can AccessKit trees from modules be merged into the host's? Yes, see
      `FINDINGS.md`.
- [ ] Optional: tray icon. Not with `tray-icon` 0.29: it brings in `option-ext`, whose licence (MPL-2.0) is not
      accepted here.
- [x] Write `FINDINGS.md`: results against each success criterion, and a go or no-go.

Phases 6 to 8 come from looking at what applications on the NetBeans Platform needed most. The tasks of 6 and 7 are
done, some of 8 are open, and 9 is optional and was not started.

### Phase 6: selection and change messages
Side panels and menus can follow what is selected elsewhere, and modules hear about changes instead of
asking in every frame.

- [x] The host keeps the current selection: a list of items, each with a type name and bytes. A module sets it
      through a function appended to `HostApi`. `search` highlights the note that is selected in `notes`.
- [x] A module can report that one of its services changed. The host tells the loaded modules that list the
      service in `requires`. It loads no module just for this. They also hear it when the provider fails.
- [x] Both arrive as a new message, sent after the frame and never from inside another call, so that they
      can't cause re-entrant calls. Several changes in one frame arrive as one. A module that changes
      something in response is answered in the next frame, so two modules can't loop without end in one.
- [x] Commands can name the type of item they need in the manifest. The shell disables them otherwise.
      `File/Delete note` is the first one.
- [x] `search` keeps its list and fetches the notes only after a change.
- [x] The host keeps what a panel drew, and asks for a new frame only if the panel got input, asked for a
      repaint, was hidden, or changed its size, place, scaling, theme or focus. Input for another panel of
      the same module, a changed service, a command and a service call count too. The risk is a panel that
      shows old content because its module forgot to ask for a repaint.
- [x] The Problems menu names open panels whose frames are often slow: one in four of the last 64 took more
      than 8 ms. The name goes when that time is below 4 ms.

**Gate:** a panel in one module follows the selection in another without linking to it. A menu item is
enabled only while a note is selected. While one panel animates, an idle one beside it is not asked for
frames, and a test proves that nothing stays out of date. The time for `search` with 1000 notes, measured with
`cargo xtask measure`, no longer grows with the length of the notes when nothing changes.

### Phase 7: drag and drop between modules
- [x] A module starts a drag with items like those of the selection, and a label. The host draws the label at
      the pointer, across panels.
- [x] The panel under the pointer hears the position and the types on offer, and answers whether it accepts
      them. It gets the bytes only when they are dropped.
- [x] Escape, leaving the window, and a panel that closes or fails all end the drag. The source learns
      whether the items were accepted.
- [x] Files dropped from the desktop arrive the same way, as paths. winit 0.30 does not say where the pointer
      is meanwhile. On macOS the shell asks the system. Elsewhere it refuses the files, until that is built.
- [x] `abi` stays at 1. The plan was to add input events, which would change the wire format and break all
      modules. New messages and host functions do the same, and older modules just accept nothing.

**Gate:** a note can be dragged from `search` into a panel of another module, on another egui version. A
target that panics during a drop does not stop the shell. A person tries it, including dropping a file.

### Phase 8: GPU canvas
A module draws into a texture, and shows it in its panel like any other image. egui content above and below it,
clipping and scrolling then work as usual. The shell owns the GPU device and the texture. It passes native
handles, which are C pointers or numbers, so no Rust type crosses the boundary and versions may differ.

| The shell runs on | It hands over | A `wgpu` module | A module using OpenGL directly |
|---|---|---|---|
| wgpu on Metal | device, queue, texture | **Works**, wgpu 31 in a shell on 30 | No |
| wgpu on Vulkan | instance, device, queue, image, enabled extensions | **Works** from Vulkan 1.3 on, wgpu 31 in a shell on 30 | No |
| wgpu on DX12 | device, queue, texture | **Works**, wgpu 31 in a shell on 30. Needs wgpu 31 or later in the module | No |
| OpenGL | function loader, texture | wgpu has the functions, except perhaps on macOS; not tried | **Works in a test**, but drawing directly to the window |

- [x] The shell can run on wgpu or OpenGL, chosen when it starts (`--renderer`). wgpu is the default, as in eframe.
- [ ] The manifest says which of these a module can use. A panel that can't draw says why, and other panels
      are not affected.
- [x] A way to get the handles. A message was planned. A function of the host, `canvas`, is simpler: the module
      asks for a canvas while it draws its panel, and draws into it at once. So a canvas is drawn only when its
      panel is, and `abi` stays 1. The format is always the one that egui's renderer needs.
- [x] An SDK feature, off by default, that turns the handles into a `wgpu::Device`, `Queue` and `Texture`. Only
      this part and the one that reads the handles differ by platform. Module authors write ordinary wgpu
      code. Done for Metal, Vulkan and DX12.
- [ ] A canvas drawn by the CPU, which works everywhere and in tests.
- [ ] Keep OpenGL state apart: save and restore what egui relies on.
- [ ] A lost device, resizing, a change of scaling, and a module that panics while drawing.
- [x] A test module `scene`.
- [ ] Frame times with it in `cargo xtask measure`.

Metal came first, then Vulkan on Linux, then DX12 on Windows.

**DX12** has the rules of Vulkan for states and for the memory of a texture, in `backend::DX12` of `pw-abi`. The
device and the queue can be retained. Nobody may turn on the debug layer after the shell made its device, since that
removes the device. So the SDK opens its instance without wgpu's debug flags. On Windows, a test reads what the debug
layer reports. With a wrong state at the end of a frame, it failed while the tests of the pixels passed.

**What Vulkan needs beyond Metal.** The rules are part of the contract, in `backend::VULKAN` of `pw-abi`:
- *Layouts.* Each wgpu keeps track of an image's layout by itself. So the image is always in the layout for reading in
  shaders when it changes hands. The SDK puts it back after each frame of a panel.
- *Lifetime.* Nothing can be retained. The shell never destroys its device, and drops a canvas only when the GPU has
  finished all work that was submitted before.
- *What is turned on.* wgpu looks at what the graphics card can do, not at what the shell's device has turned on. wgpu
  30 and 31 agree on that from Vulkan 1.3 on. **Compare them again before changing either version**; the comment in
  `canvas_vulkan.rs` says what to look at.

Pixels look right even if the layouts are wrong, so the tests don't notice. Vulkan's validation layers do:
`docs/LINUX.md` says how to use them.

**Gate:** `scene` draws with a different wgpu version than the shell, next to `notes`, while tabs are dragged
and resized. The validation of Metal and Vulkan reports nothing. The OpenGL shell still works.

On Linux, all of this was checked on one computer, except resizing tabs by hand. The project owner moved the tab of
`scene` into a floating window and around in there, on Wayland. On macOS and Windows, the project owner saw `scene` draw
in a window. Whether tabs were moved or resized there was not recorded.

**Limits.** The GPU has no walls between modules: one that hangs it, or breaks the rules for the shared queue,
affects the whole shell. `wgpu`'s functions for native handles are `unsafe` and change between versions. On
Vulkan, only one thread at a time may use the queue, so canvases are drawn on the UI thread.

**Not chosen:** describing GPU commands as bytes for the shell to run would work on every renderer, and let
the shell check them. It means defining and maintaining a graphics interface of our own, and modules
couldn't use existing `wgpu` libraries. wgpu's `custom` feature could hide this behind its normal interface, but
its traits change with each version.

### Phase 9: a panel in a window of its own (optional)
Floating panels stay inside the shell's window. Stretched across two monitors, that is probably good enough, so this
is nice to have. It was not tried; what follows comes from reading the code of egui, winit and the shell.

- [ ] A menu item opens a panel in a window of the operating system. Closing that window brings the panel back as a
      tab.
- [ ] `Panel::reuse` and `Drags::advance` go by the number of the frame. egui counts frames for each window, so both have
      to change, with tests that a panel shows nothing old after it moved. Focus and F6 work across windows.
- [ ] The layout keeps which panels have their own window. On Wayland it can't keep where the window was.
- [ ] Frame times with two windows. The simpler kind of window in egui (`show_viewport_immediate`) draws all windows
      whenever one needs it.

Modules only hand over meshes, so the contract should not change.

**Gate:** `scene` runs in its own window on a second monitor, beside `notes` in the main one. A person tries it.

**Left out:** dragging tabs or items from one window to another. `egui_dock` can't do it, and winit 0.30 does not say on
Wayland where windows are.

### The roadmap from phase 10 on
The **data historian** drives it: a program for looking at measurements over time, from Postgres and from
[bulkhead](https://github.com/jrobhoward/bulkhead). Each phase adds what the historian needs next, or is a part of the
historian that shows whether the phases before were good enough. `docs/NETBEANS.md` has the research behind this.

| Phase | What it adds |
|---|---|
| 10 | Several panels of one kind, "modified" marks, a question before closing |
| 11 | Dialogs, progress, answers that come later |
| 12 | Keyboard shortcuts and standard commands |
| 13 | Historian with made-up data |
| 14 | Options window with pages from modules, themes, name and icon |
| 15 | Historian on Postgres |
| 16 | A harness, with which a module can be tested without the shell |
| 17 | Live values and alarms from bulkhead |
| 18 | A client for a cluster of bulkhead: a view of its nodes, and modules that start with the shell |
| 19 | The window and its panels as each operator left them, a place for minimized panels, and context menus |
| 20 | Properties of what is selected, and alarms that nobody can miss |

What is left of phases 5 and 8 waits, unless the historian needs it. Phase 9 is optional. As before, the designs are
starting points, and nothing below was tried unless it says so.

### Phase 10: several panels of one kind
Each panel in a manifest existed once before this phase. A program with charts needs several, each with its own content. This phase
comes first because it changes the contract most.

- [x] The manifest says that a panel can exist several times. Each copy gets the panel's ID with a number, such as
      `trend.chart#2`. IDs in manifests can't contain `#`, so nothing clashes, and `FrameIn` stays as it is.
- [x] New functions at the end of `HostApi`: open another copy, show one that is open, and set the title and the
      "modified" mark of a panel. Section 5.5 has the rules.
- [x] A new message says that a copy was closed for good. The shell, the SDK and the module then free what belonged to
      it. A closed panel that exists once still keeps its memory, about 4 MB.
- [x] The layout keeps the copies. The module keeps their content in its saved state, under the same ID.
- [x] Before a modified copy closes, the shell asks: save, discard or cancel. No call waits for the answer. For "save",
      the shell sends the module a message, and closes the tab once the mark is gone.
- [x] When the shell closes, it asks once, with a list of all modified panels. Modules are then told that it closes.
- [x] `notes` can open any number of notes in tabs of their own. Such a tab keeps changes until they are saved, so that
      there is something to ask about.

**Gate:** a person opens two notes side by side, changes one, is asked when closing its tab and when closing the shell,
and finds both tabs after a restart. A test does the same with a module on egui 0.35. Modules built before this phase
still work without a new build. The memory of closed copies is given back, which is measured.

**Status, 2026-12-30:** the tests pass on Linux, also with a module on egui 0.35. Bundles from before this phase work
there unchanged, and the memory of closed copies is given back (`FINDINGS.md`). The project owner tried it by hand on
Linux and reported that it works. The single steps were not recorded. Nothing was run on macOS or Windows.

### Phase 11: dialogs, progress and later answers
Everything runs on one thread, so no call can wait for the user, a disk or a database. Answers have to come later.

- [x] A service can answer later, with a new message to the caller. If the provider fails meanwhile, the caller gets an
      error. If the caller fails, the answer is dropped. Section 5.5 has the rules.
- [x] The shell provides services of its own. Modules list them in `requires` like any other, so an older shell refuses
      the module with a clear reason, and `HostApi` does not grow with each of them.
- [x] `shell.dialogs`: messages, questions, and the system's dialogs to open and save files. The plan was to use `rfd`
      everywhere. It can't close an open dialog, so Linux has `ashpd` instead. Section 5.6 has the rules.
- [x] `shell.status`: a status line, progress with a cancel button, and notifications. Section 5.6 has the rules.
- [x] `notes` saves a note as a text file. `crashy` can fail while its dialog is open.

**Gate:** a person saves a note through the system's dialog. Other panels keep working while a dialog is open and while
a long task runs, and the task can be cancelled. A module that fails leaves no dialog and no progress behind.

### Phase 12: keys and commands
- [x] Commands in the manifest can have a shortcut, written once for all systems: `Mod+S` is Command+S on macOS and
      Ctrl+S elsewhere. Menus show it. If two modules want the same one, the first keeps it, and the Problems menu
      says so.
- [x] The shell looks for shortcuts before the panel gets the key. Keys that text fields need can't be taken. Section
      5.1 has the rules.
- [x] Standard commands go to the panel with the focus: save (the message of phase 10), undo, redo and find. A panel
      says which of them it can do at the moment. Section 5.6 has the rules.
- [x] A command can be searched by name and run, with a simple search of our own. `nucleo-matcher` is under MPL-2.0.
      Section 5.7 has the rules.
- [x] The menus can be opened from the keyboard. Section 5.7 has the rules.

**Gate:** a person writes, saves and finds a note without the mouse. Shortcuts of standard commands act only on the panel
with the focus, and those of a module work anywhere. A test types every key that text fields need, and none is lost.

### Phase 13: historian with made-up data
Four new modules, on `egui_plot` and `egui_table`. None of them links to another. They share the crate
`libs/historian-data` with the types that they send each other, which knows neither the shell nor egui. `notes` and
`search` wrote such types twice at first. Since 2027-01-01, they share `libs/notes-data`.

- [x] `source` provides a service: which tags there are, and the values of some tags for a time range. It reduces them
      to the lowest and highest for each pixel, on a thread of its own, and answers later. The values are calculated.
      The parts that it reduces begin at round times, so that charts don't flicker when they are moved.
- [x] A service has one provider. So every kind of source goes into this one module. The setting that chooses between
      them comes with the second one, in phase 15.
- [x] `tags` shows the tags as a tree. They can be selected and dragged.
- [x] `trend` is a chart, and can be open several times. Tags are dropped on it. Zooming and moving ask for new
      values, and the old ones stay until those arrive. Tags with different units are in plots of their own, one above
      the other with the same time axis, since several scales in one plot are easily misread.
- [x] `table` shows the same values as numbers, and saves them as CSV. It follows the chart that the user worked with
      last, which the chart makes the shell's selection.
- [x] Charts in `cargo xtask measure`. `FINDINGS.md` has the numbers.
- [x] Popups are still cut off at the edge of their panel. Find out whether that is bearable in a small chart, or whether
      the shell has to draw them. It is: egui moves a popup inward, so only one that is larger than its panel is cut off.
      The hints of a chart fit into a panel of 240 x 170 points.

**Gate:** a person drags tags into two charts with different time ranges, zooms, saves a CSV file, and finds the charts
again after a restart. A chart with 8 lines stays below 8 ms at p99, where the shell begins to call a panel slow. In a
throwaway benchmark without a window it took 4.3 ms. With 40 lines it took 24.6 ms: if so many are needed, the chart
has to be drawn on a canvas of phase 8.

**State:** the first part passes as an automated test (`historian____tags_to_csv____charts_are_back_after_a_restart`), and
`trend` with 8 lines takes 3.1 ms at p99. The project owner tried the rest on Linux with Wayland on 2026-12-30, and
reported that it looks good. The single steps were not recorded.

### Phase 14: settings and appearance
A module that has settings adds a page to one Options window. One that has none does nothing.

- [x] The manifest can list settings pages, each with an ID and a title. The shell shows them in its Options window,
      beside its own pages. An older shell ignores the list.
- [x] The module draws its page like a panel, with the same messages, so a page can hold anything that a panel can. The
      module is loaded when its page is opened, not when the window is.
- [x] Changes count at once, and the module keeps them in its saved state. A page that needs a confirmation, such as a
      connection, has a button for it. OK, Apply and Cancel for all pages, as in NetBeans, would need more messages.
- [x] A module can ask the shell to open its page. In phase 15, `source` does so if it has no connection yet.
- [x] The shell's own page: light, dark or as the system, and the size of the interface.
- [x] Name, icon and the About window come from a file, so that a program built on the shell needs no change in its
      code.
- [x] A menu item that resets the layout. Copies of panels stay open, since closing one is for good.

**Gate:** `notes` (egui 0.38) and `search` (egui 0.35) each have a page, and the shell knows nothing about either.
Opening the window loads no module by itself. A page that panics leaves the window and the other pages usable.
Settings are there after a restart. A change of theme reaches all panels.

**State:** each part of the gate passes as an automated test on Linux, in `shell_tests.rs` (names that begin with
`options____`). The project owner tried it on Linux with Wayland on 2026-12-30, and reported that it looks good. The
single steps were not recorded.

**Later:** simple settings that the shell draws from a list in the manifest (see "Declarative UI" in section 9). They
would need no code in the module, and could be searched.

### Phase 15: historian on Postgres
The licences of `tokio-postgres` 0.7, `keyring` 4 and `rustls` 0.23 were checked with `cargo deny` on 2026-12-30, and
all are accepted.

- [x] `source` reads from Postgres with `tokio-postgres`, on a thread of its own. The database reduces the values.
      `libs/historian-postgres` does the reading, and can be tested without the shell. A table with the lowest and
      highest value of each minute, which triggers keep up to date, makes long time ranges fast: 8 tags with 20.7
      million values took 0.09 s with it, and 1.3 s without.
- [x] The tables are documented (`docs/POSTGRES.md`), and a tool fills them with made-up values for trials and tests.
- [x] A settings page for the connection. The password goes into the system's keychain with `keyring`, since saved
      data is not encrypted. The keychain is only asked if the server wants a password, since the user may have to
      unlock it.
- [x] A lost connection shows in the status line, and `source` tries again. Charts keep what they show. It waits for a
      second at first, and for up to 30 seconds later. It does not try again if the server refuses the user or the
      password, and opens its page then.
- [x] Encrypted connections, with a crate whose licence is accepted: `rustls` with `aws-lc-rs`, since `rustls` calls its
      provider with `ring` deprecated. The certificate of the server is always checked, against those of the system or
      those in a file. There is no choice to encrypt without that check, since it would only look safe.

**Gate:** with at least 10 million values, the time from zooming to the new values is measured and reported; the goal
is under one second. Stopping the database never freezes the shell.

**State:** measured and tested on Linux, without a window. With 25.9 million values, new values were there after 40 to
140 ms. When the server was stopped, frozen and started again, no frame took longer than 41 ms in a build without
optimization. `FINDINGS.md` has both. The project owner used it in a window on Linux with phase 17. The single steps
were not recorded, so rows 51 to 55 of `docs/LINUX.md` are still open. It was not tried by hand on macOS or Windows.

### Phase 16: a test harness for modules
**State:** passed on Linux, in tests without a window. macOS and Windows were not tried. `scene` has a test too, but
only without a GPU, since the harness has none. `FINDINGS.md` has the times and the mistakes that were tried.

A module can be built without the shell, and its own tests check its logic. They can't check its panels, since only the
shell can make a `Host`. Such tests are in `crates/pw-host/tests` today. They need the built library, and click at
fixed pixels. Whoever writes a module in another repository has nothing of the kind.

- [x] `panework::testing`, behind the feature `testing`. A `Harness` runs a module in the process of the test,
      without a library, a window or the shell. It gets the manifest and a saved state. Input and output take the same
      way as in the shell, so events that don't get through there don't get through here. A panel is only drawn for the
      same reasons as in the shell.
- [x] Panels and settings pages are used by the text that they show, not by position: "click on 30 days". It comes from
      what was painted, and from what egui tells screen readers.
- [x] Stand-ins for services of other modules, which answer at once, later or not at all. The harness keeps what the
      module does with the shell: the selection, drags, dialogs, the status line, commands, titles and panels to show.
- [x] A test can wait for a thread of the module, and ask the module's own services.
- [x] It works with egui 0.35 and 0.38. `notes`, `search`, `tags`, `trend`, `table` and `source` have tests with it,
      each in its own directory.
- [x] The harness and the shell refuse and allow the same things. The same steps run in both, with one list of results.
- [x] `docs/TESTING.md` says which kind of test is for what, and how an app with its modules in one workspace can use
      them.

**Gate:** each module with a panel has tests of it in its own directory that need no shell, no library and no pixel
positions. Mistakes put into the modules on purpose make them fail, among them a panel that is not drawn again after a
change. The time that the tests take is measured and reported.

**Later:** pictures of panels in such tests, and helpers for tests with real libraries outside of this repository.

### Phase 17: live values and alarms from bulkhead
**State:** passed on Linux. With a real node and Postgres, the gate was met in a test and pictures without a window.
The project owner tried the steps of `docs/BULKHEAD.md` in a window on 2026-12-31, with values from Postgres and from
the node, and reported that it works. The single steps were not recorded.

bulkhead's `scada` example serves current values over HTTP and has alarms. Nothing was found in it that stores old
values.

- [x] An app for bulkhead that writes each change to Postgres: `examples/scada/recorder` in the bulkhead repository.
      It is in the branch `feature/scada-recorder`, which is on GitHub, but was not merged by 2027-01-01.
- [x] `source` follows the current values through `GET /scada/points`. A chart shows them after the stored ones, as
      one line. HTTP is enough for a start. The answers have no times, hold all points, and leave out everything but
      whole numbers from 0 to 65535 (seen in the code of `hmi`, bulkhead cecab07). So a value has the time at which it
      arrived. For more, bulkhead needs a better route.
- [x] Charts can follow the current time, which nothing needed before.
- [x] A crate for HTTP. `ureq` 3.6 passes the licence check only without encryption. With it, it brings in root
      certificates under CDLA-Permissive-2.0, which is permissive but not in `deny.toml`. So it is used without.
- [x] `alarms` lists the alarms and acknowledges them. `source` offers them as the service `historian.alarms`, so that
      only one module knows the node.

**Gate:** a value that changes on a simulated device shows up in an open chart and in Postgres, and its alarm can be
acknowledged. If bulkhead stops for a while, the chart shows a gap and not a line across it.

**Later:** a connection that stays open, such as WebSockets, once bulkhead accepts one. Nothing of the kind was found in
its HTTP server.

**Afterwards,** stop and reassess: what did the historian lack? Phase 20 has the answer. The project owner decided on
2026-12-31 that a client for the whole cluster comes first.

### Phase 18: a client for a cluster of bulkhead
**State:** all tasks are done. The gate passed on Linux with three real nodes, without a window (`FINDINGS.md`). Nobody
has tried it in a window yet. The other systems were not tried.

A cluster of bulkhead typically has three nodes: a primary, a standby and a witness, which decides between the two.
Until now, `source` knows the address of one node. The new module keeps a connection to each of them, shows how they
are, and lets other modules use that without knowing how it is done.

**What is there already** (tried with three nodes on one computer, with bulkhead cecab07 and its command line): each
node has a remote admin API over TLS 1.3 with pinned keys, the witness too. `GET /v1/events` is an answer that never
ends, with a line for each event, and an empty one every 15 seconds. When the primary was killed, the other two said
after 0.9 s that it was gone, and the standby said after 3.4 s that it was the primary. That was with a timeout of 1 s
for nodes and a lease of 2 s. So no WebSockets are needed for this. They could still make sense for the values of
apps, whose HTTP routes answer each request once.

- [x] **In bulkhead: a crate with only the client.** The client with TLS brought in the whole node, with its database,
      QUIC and more: 165 crates. `bulkhead-admin-client` has the client and the types of the admin API, and needs 70.
      The rest of bulkhead uses it from there. It is in the branch `feature/admin-client`, which is on GitHub. A
      small program with only this crate was tried with three nodes on Linux: it had a stream from each, and the
      answers of all, after 46 ms. It switched the primary over and back.
- [x] **`"start": true` in the manifest** loads a module without a panel or a command, so that it can tell of
      something that nobody is looking at. The shell does it after its first frame, one module for each frame, since
      loading one takes about 30 ms on Linux and 150 ms on macOS. A module that can't be loaded is listed under
      Problems, and the others go on. An older shell ignores the field. This is an exception for modules that watch
      something, not the rule. `cluster` is the first one.
- [x] **`cluster`**, a module without a panel. It keeps one stream of events to each node, on a thread of its own, and
      asks a node for its members, its standing in the pair and its apps when the stream begins and when an event says
      so. It asks for these after the stream is open, so that nothing in between is missed. How far the replication is
      comes in no event, nor does the start of an app, so it also asks every two seconds. After a lost connection it
      tries again, less and less often, up to every eight seconds.
- [x] Its page in the options has the path of a contacts file. That is the one that `bulkhead shell` uses, with the
      address and the public key of each node, and the private key of the operator. The module reads the key from
      where it is, and never keeps or shows it.
- [x] **It offers the service `bulkhead.cluster`:** what is known of each node, the last events, and commands. The
      types are in `libs/cluster-data`, like those of the historian.
- [x] **`topology`** shows the nodes: role, epoch, apps, and how far the standby is behind. Between them, it shows who
      hears whom. Each node is shown with what it says itself, since nodes can disagree while something fails. If two
      say that they are the primary, the view says so. Below are the last events.
- [x] **A notification** when a node is gone, when it is back, and when there is a new primary, also with the view
      closed.
- [x] **One command: a planned switchover.** It goes to the node that says it is the primary, after a question. The
      node decides, and a refusal is shown with its reason. The node answers before the other one has taken over, in
      the trial 0.13 to 0.26 s before. So the view says that it is under way until an event names the new primary. If
      the connection is lost before the answer, the module says that nobody knows whether it happened. It never sends a
      command twice by itself.
- [x] Tests with a server that behaves like a node, also a bad one: events that make no sense, answers of the wrong
      kind, a node that stalls, a wrong key. Lines without an end are tested in bulkhead. `docs/CLUSTER.md` has steps
      to start three nodes for a trial.

**Which node gets what.** Status comes from all three. Apps can be asked on the primary and on the standby, which has
a copy of the replicated data that can be slightly behind. The witness has no apps and no data. Commands for apps go
to the primary. Commands for the cluster differ: a deployment goes to both, and only the standby can be told to take
over without its partner.

**Limits that are known before the start:**

- bulkhead has no operators who may only read. A key that can watch can also stop and deploy apps. That is a lot for a
  desktop program, and the page in the options has to say so. Operators with fewer rights would be a change in
  bulkhead.
- The admin API makes no promise between versions of the client and the node. So unknown fields are ignored, and an
  answer that can't be read is shown for that node only.
- The clocks of the computer and of the nodes may differ by 60 seconds at most. Otherwise, the node refuses the
  client.
- The client crate needs Rust 1.99, and panework 1.95. A module can need a newer Rust than the shell, but
  `cargo xtask check` has to know that.
- The crate is fetched from the repository of bulkhead on GitHub, at a fixed revision of the branch
  `feature/admin-client`. `deny.toml` allows this one source. If the branch is deleted without being merged, the
  revision can be gone, and `cluster` can't be built any more.

**Gate:** on Linux, with three nodes. The view shows all three with their roles within two seconds after "Connect".
The primary is killed: the view shows the lost connection at once, then what the other two say, and the new primary
within half a second after that node says so. A notification says it too, with the view closed. When the node is back,
it is shown as the standby. A switchover from the view swaps the two. A wrong key affects only its node. While nothing
changes, the shell does not draw. The shell has no word of bulkhead in its code.

**Not in this phase:** deploying, stopping and upgrading apps, logs, values of apps, and `source` finding the primary
by itself.

### Phase 19: everything where the operator left it
**State:** the tasks are done. The project owner asked for it on 2026-12-31. All of it was tried on Linux with real
windows that nobody could see (`FINDINGS.md`), and by nobody at a desk yet. So the gate is open.

Operators have an arrangement that they prefer, and expect it when they start the program. Three things are in the way:

- **The window always started with 1024 × 700 points.** The panels were saved, but the window around them was not. That
  also damaged what was saved: egui keeps floating panels within the window. In a test, one at (1500, 700) was moved to
  (464, 380) at the next start, and was saved there.
- **A panel can't be put away.** The triangle beside the tabs folds a panel where it is. It still takes up room there,
  and is open again after a restart.
- **No way from an item to what can be done with it**, other than dragging it or finding the right menu. Only tabs have
  a menu of their own, which comes from `egui_dock`.

**In the contract:** `abi` stays at 1, and `HostApi` does not change. The manifest gets `context_menus`, which an older
shell ignores. The shell gets one more service, `shell.menus`. A module that requires it is refused by an older shell,
with the reason, like for any other service. Nothing else here concerns modules.

- [x] **The window** has the size that it had, and is maximized if it was. The size from before it was maximized is
      kept too. It is part of the layout, since the places of floating panels make sense only with it. Where the window
      is stays up to the system: on Wayland, a program can neither know nor choose that. If the monitors are others than
      before, a window that is too large for them gets smaller. eframe can keep the size of a window too, but makes it
      fit on one monitor, and has a file of its own for it.
- [x] **A strip for minimized panels**, at the bottom of the window. The triangle sends a floating panel there, and a
      click on its name brings it back to where it was, in the same size. A panel in the strip is not closed: its module
      goes on, it keeps its mark if it is modified, and it is still in the strip after a restart. If a command or a
      module shows it, it comes back too. This works without the mouse.
- [x] **Docked panels** go to the strip as well. They are harder, since their neighbours may have been moved or closed
      in the meantime. If one was moved, the panel goes beside it there. If none of them is docked any more, it goes
      where its manifest wants it. `egui_dock` has nothing for any of this, but says when a panel was folded, so the
      shell can take it out of the dock and remember its place.
- [x] **Named layouts.** The user saves the current one under a name, switches between them, and chooses the one that
      the program starts with. Without a choice, it starts as it was left. Each has its size of the window. A panel
      with changes that are not saved goes to the strip when switching, unless the layout has it. Each operator has an
      account of their own (open question 9), so the program does not ask whose layout to take.
- [x] **Copies in layouts.** A layout with charts is of use only if they are still there when it is used again. So a
      copy that is in a saved layout is hidden, and not closed, when its tab closes or another layout is used. It closes
      for good when no layout has it any more. One that is in no layout goes to the strip when switching, since nothing
      would lead to it otherwise.
- [x] **Context menus.** `"context_menus": [{ "kind": "historian.tag", "command": "trend.new" }]` puts a command into
      the menu for a kind. A module selects the item under the pointer and asks `shell.menus` for the menu. The shell
      draws it above all panels, so it is not cut off, with the entries of all modules. Shift+F10 and the Menu key open
      it from the keyboard. `tags`, `notes` and `trend` use it.
- [x] Wrong use, in `pw-rules` and the steps of `crashy`: a menu without a selection, for a panel that can't be
      seen, or again in every frame; a command that does not exist, which makes the manifest invalid. The harness can
      open menus.

**Gate:** on Linux, in a window that a person looks at. With the window across two monitors, a chart floating on the
second one and the alarms in the strip, all of it is there again after a restart. The same with the window maximized. A
click in the strip brings the alarms back to where they were. Two layouts with names can be switched, and the program
starts with the chosen one. A right click on a tag offers a new chart, and the menu reaches beyond the panel. All
modules from before still work without being built again.

**Not in this phase:** panels in windows of the system (phase 9), a toolbar, a menu for text fields, and a login of the
shell's own.

### Phase 20: what is selected, and what must not be missed
**State:** the tasks are done, and the gate passed on Linux on 2026-12-31, in a KWin session without a screen. Nobody
has tried it at a desk yet. `docs/LINUX.md` has the steps, from 78 on. macOS and Windows were not tried.

- **The alarm.** With a node, a recorder and a Postgres server for the trial, and the panel of the alarms never opened,
  the notification was there 0.46 to 0.76 seconds after the value of 200, in four shells at once.
- **The unit.** `bar` was typed for one tag, and another one was clicked without Enter. The first one got the unit, and
  a plot of its own in the open chart. Both were the same after a restart.
- **No right to write.** The page says "permission denied for table tag", and keeps the text. The first trial showed
  that this can come too late to be read: the database refuses a text while the mouse button that selects the next tag
  is still down. Now a notification says it too.
- **Modules from before.** All eleven bundles from before this phase were loaded, and charts, tags and menus worked. The
  View menu has no "Properties" then. The old `table` also works with the new `trend`.
- **The shell's code** has no word of the historian.

Two things were missing when the historian was used with real values:

- **Tags without units.** What the recorder writes has none, and no module can add them. Tags with the same unit share
  a plot, so a counter in the thousands made a step from 101 to 180 almost invisible.
- **An alarm nobody hears of.** A module is loaded when it is first used. So nothing tells of an alarm until somebody
  has opened the panel with the alarms.

Of the eight programs in `docs/NETBEANS.md`, seven have a window with the properties of what is selected. The shell
already has the parts: one selection with kinds, and pages of modules in its options.

**In the contract:** `abi` stays at 1, and `HostApi` does not change. The manifest gets `properties`, which an older
shell ignores.

- [x] **`alarms` starts with the shell**, as phase 18 makes possible, and sends a notification when an alarm is
      raised. Those within five seconds are one notification, and an alarm that comes and goes is told once, until
      somebody acknowledges it. It brings in `source`, which then only asks the node for alarms. So the keychain is not
      needed at the start. If the node can't be reached, `source` says so in a notification, since nothing else would.
- [x] **A panel with properties.** `"properties": [{ "id": "source.tag", "kind": "historian.tag", "title": "Tag" }]`
      says that a module has a page for a kind of item. `View/Properties` is a panel of the shell that shows the page
      for what is selected. The module draws it like a page of the options, and knows the selection already. Several
      modules can have a page for one kind, and the user switches between them. The shell knows nothing about any of
      them.
- [x] **`source` has a page for tags**, with the unit and the description. They can be changed if the values come from
      Postgres and a new setting allows it, which is off at first. The connection stays read-only apart from this one
      statement, and the user in the database needs one more right: `UPDATE (unit, description)` on `historian.tag`.
      What was typed is saved for the tag that it was typed for, also if another one is selected in between. Charts
      take the new unit at once. The recorder of bulkhead does not touch tags that exist. A text is saved with Enter,
      or when its field is left. Only that column is written, so two people who change different ones don't undo each
      other's work.
- [x] **`trend` has a page for charts**, with the start and the end of the time range as text. So far, there are only
      buttons and the wheel. It is also the second module with a page, without which nobody would see whether the
      design fits more than one.
- [x] The context menus of phase 19 get the entry "Properties".
- [x] Wrong use, in `pw-rules` and the steps of `crashy`: a page that panics. The harness can open pages.
- [x] `table` follows the time if its chart does. Before, it showed the range from when the chart was last used. The
      chart says so with a second item in the selection, `historian.follows`. So bundles of `table` from before still
      understand the first one.

**Gate:** on Linux, with the node and the database of phase 17. After a start with the panel of the alarms closed, a
value of 200 leads to a notification within three seconds. The unit `bar`, typed into the properties, gives the tag a
plot of its own in a chart that is open, and is still there after a restart. With a user who may only read, the page
says why it can't be saved. The shell has no word of the historian in its code, and all modules from before still work
without being built again.

**Not in this phase:** adding or deleting tags, limits of alarms (they are in the configuration of the node), a toolbar,
and shortcuts that the user can change.

### Order of work
The project owner agreed to this order on 2027-01-01. Each step ends with a stop. Themes came next in an earlier order
from that day. They have low priority now, since light and dark are there already.

| Step | What | Why there | Size |
|---|---|---|---|
| 1 | **One workspace for the usual modules.** Done | The first build of all modules takes 6 to 7 minutes, see below | Small |
| 2 | **Phase 21: what every program has.** The tasks are done | Needs nothing new from modules, and every program has it from then on | Medium |
| 3 | **Clean up the SDK.** Done | Before more modules are written. Modules call services with types, and the SDK turns these into bytes. `Host` is split into a part for the UI thread and a `Waker`, which other threads can keep. The internal trait `DynModule` went away | Medium |
| 4 | **One change of `abi`.** Done | For what can't be added otherwise, so that modules break only once and before others write any: a service learns which module calls it, and touch and pinch reach the modules. What phases 22 and 23 need is settled, see below | Medium |
| 5 | **Two repairs.** Done | The newest version of a module is used, and tests no longer fail because a computer is slow | Small |
| 6 | **Phase 23, first part: a text editor.** The tasks are done | The first module that is used every day. It shows whether Open, Save as and the tabs are good enough | Medium |
| 7 | **Phase 23, second part: keys of Vim, and colours for the syntax.** The tasks are done | Wanted by the project owner for their own use | Medium |
| 8 | **Conventions of desktop programs** | What was left out of phase 21: menus with Alt and a letter, shortcuts that the user can change, and a maximized tab | Medium |
| 9 | **Phase 24: diagrams with live values** | Shows more of bulkhead than charts do | Medium |
| 10 | **Updates of modules from a folder** | The newest version is used already. `Help/Check for updates…` is missing, which looks into a folder before it ever looks into a network | Small |

### A faster first build
**State:** done on 2027-01-01.

Each module compiled egui and all else anew, although ten of the eleven use the same version, 0.38.1. Now the eight that
need nothing special are in one workspace in `modules/`, with one lock file. `search` (egui 0.35), `scene` (another wgpu)
and `cluster` (Rust 1.99) are still on their own. They go on proving that a module can choose its versions.

Measured on the Linux computer (Threadripper 1950X with 16 cores), release builds from nothing, without downloads, one
run each:

| Way | Modules | Time | On disk |
|---|---|---|---|
| Before: each module by itself | 11 | 402 s | 4.5 GB |
| The same, with one directory for what is built | 11 | 238 s | 2.0 GB |
| Now | 11 | 159 s, of which 58 s for the eight | 2.1 GB |

While the program runs, nothing is different: each module still has its own copy of egui in its library, and only bytes
cross the boundary. In one workspace, a feature that one module turns on is compiled into the SDK for all, such as
`markdown` for `trend`. That made the bundles of the eight up to 17 KB larger.

### A cleaner SDK
**State:** the tasks are done, since 2027-01-01, and the gate passed on Linux. macOS and Windows were not tried.
`FINDINGS.md` has the measurements, under "Services with types".

Modules built requests and read answers as bytes, and each did it a little differently. This changed before others write
modules. **In the contract:** nothing changes, neither `abi` nor the bytes of any service. Modules that were built before
work with the new ones and with the shell, in both directions. Their source has to be adapted.

- [x] `DynModule` goes away. `UiModule` no longer asks for `Default`, only `export_module!` does.
- [x] `Host` stays on the UI thread, which the compiler checks. Other threads get a `Waker`, which can do one thing: wake
      the module.
- [x] A new crate, `pw-service`, describes a method of a service with the types of its request and its answer. It does not
      know egui, so that the crates in `libs/` can use it. The SDK passes it on to modules.
- [x] Modules call services with these types. The ID of a request knows what kind of answer comes, also for dialogs and
      tasks.
- [x] Modules answer with these types, in one place for answers at once and later.
- [x] `notes` and `search` share the description of `notes.store`, in `libs/notes-data`. Before, each had its own.
- [x] Large answers are still encoded and read on other threads, as `source` and `table` do.

**Gate:** no module handles the bytes of a service itself. All tests pass, also with the modules from before. Frames take
no longer than before.

### One change of `abi`
**State:** passed on Linux on 2027-01-01, in tests and in a KWin session without a screen. Touches came from a program
there. A real touch screen was not tried, and neither were macOS and Windows. `FINDINGS.md` has the results.

Modules that were built with `abi` 1 have to be built again, once. Nobody else has written any yet. So this is the time
for everything that can't be added later, and for a format that lets the rest be added without such a change.

**What belongs in it:**

| What | Why it can't wait |
|---|---|
| Each event in `FrameIn` is encoded on its own, and modules ignore what comes after the fields that they know | With `abi` 1, a new kind of event or a new field makes a module refuse the whole message |
| What a panel asks for besides its picture, such as text for the clipboard, is a list in `FrameOut`, encoded in the same way | The same in the other direction. The shell skips what it doesn't know |
| A service gets the ID of the module that calls it | A new field in a message that modules of `abi` 1 read strictly |
| The corners of triangles are plain bytes, as the vertices are, instead of numbers of different length | Another encoding of what is there. It takes less time, see `FINDINGS.md` |
| Touch, pinch and turning with two fingers. Whether scrolling begins or ends, and with what. The place of a key on the keyboard. The part of an unfinished text that an input method is converting, and whether to break it off | The last ones are new fields in events. The others could come later now, but `egui` already handles them |

**What does not,** since it can be added later:

| What | How |
|---|---|
| Colours of a theme (phase 22, not planned at present) | A new message. Modules from before refuse it, and follow light and dark |
| Opening a file, and asking for a file to open (phase 23) | A new message, and a field in the manifest |
| `Save as` (phase 23) | A new version of the service `shell.commands` |
| A panel that takes keys of the shell (phase 23) | A new kind of `UiOutput`. An older shell skips it |
| Images in the clipboard, and pasting with the middle button | New events, and a new entry in the list of `FrameOut` |
| Which module ran a command | A field at the end of `COMMAND`. Nothing needs it yet |
| Accessibility | A new message in each direction, see section 11 |

The ID of the caller is information, and no protection. Modules are native code in one process, and an ID is what the
manifest says.

- [x] `abi` 2, with a format that can grow in both directions. A bundle for another version is refused, and the shell
      says whether the module or the shell is too old.
- [x] `Request::caller()` in the SDK, for answers at once and later. Tests of modules can choose the caller.
- [x] The corners of triangles as plain bytes.
- [x] Touch, zoom and turning reach the panel where the fingers were put down.
- [x] A long touch opens the menu for what is selected.
- [x] The other details of input that were dropped.

**Gate:** old bundles are refused with a reason that a user understands, and the shell goes on with the others. A chart
can be zoomed with two fingers. Events and entries that are not known are skipped, in both directions. Frames take no
longer than before. All checks pass.

### Phase 21: what every program has
**State:** the tasks are done, since 2027-01-01. Nobody has gone through the gate at a desk yet. `docs/LINUX.md` has the
steps, from 85 on. macOS and Windows were not tried. `docs/CONVENTIONS.md` has the menus and rules, and where they come
from.

Tried on Linux in a session without a screen, with real pointer and key events:

- All eleven bundles from before this phase were accepted, with no Problems menu, and a note could be written. `notes` and
  `trend` have "New note" and "New chart" directly in `File` then, and no texts in `Help/Documentation`.
- `notes` was turned off with the keyboard. After a restart, neither its library nor that of `search`, which needs it, was
  in the memory of the program. Turned on again, all panels were in the same places as before.
- Ctrl+Q ended the program in the usual way.

In tests without a window, three runs with random clicks and keys, 4024 steps in all with six modules, led to no panic.
They had 62 restarts in them, with modules turned off and on at random. No panel was lost or there twice afterwards.

- [x] `File/Exit` with `Mod+Q`, called Quit on macOS. It asks about changes like the X of the window does. On macOS,
      winit's own menu probably ends the program without asking, so that has to be tried there.
- [x] `File/Close` with Ctrl+F4, or Cmd+W on macOS, for the tab that was clicked or used last. The keyboard goes on in
      the tab that shows there now.
- [x] `Edit` with Cut, Copy, Paste and Select all. A right click in a text field opens a menu with the same entries.
      Modules need nothing for it. But only those that are built again keep the selection when the button is pressed.
- [x] `File/New` as a submenu, at the top of the menu. `notes` and `trend` have moved their entries there.
- [x] `View` with Larger, Smaller, Normal size and Full screen (F11).
- [x] `Help/Keyboard shortcuts`: a list of all of them, from the shell and the modules.
- [x] `Help/Documentation` with F1. A module has its texts as Markdown files in its bundle and lists them in the
      manifest. The shell shows them without loading the module, in one window with a list, like the options.
- [x] `Tools/Modules…`, a page in the options. It lists all bundles that were found: name, version, file, what they
      add, and whether they are loaded, failed or turned off.
      - Each can be turned off and on. That counts from the next start, since modules can't be unloaded.
      - Before one is turned off that others need, the page says which ones stop working. They are not listed as
        problems then.
      - Panels of a module that is off keep their places in the layouts.
      - There is no order of priority for all modules. The order matters only if two want the same ID, service or
        shortcut. The page shows such a conflict, and the user chooses who gets it. For IDs and services, that means to
        turn the other module off, or to choose another file with the same module.
- [x] The same choice for shortcuts. It counts at once, since no module has to be loaded for it.
- [x] `program.json` can name modules that are off at first. `crashy` is one, so that its ten entries vanish from `Tools`
      unless somebody wants them.
- [x] A menu entry that does not work yet is not added, also not as a disabled one.

**Gate:** a person finds each entry of `docs/CONVENTIONS.md` that is planned for this phase, and uses it with the mouse
and with the keyboard. A module that is turned off is not loaded at the next start, adds nothing to the menus, and its
panels are back in their places when it is turned on again. Modules from before work without being built again.

**Not in this phase:** a toolbar, maximizing a tab, letters in menus (Alt+F), and shortcuts that the user can change.

### Phase 22: themes
**State:** proposed, with low priority since 2027-01-01. Light and dark are enough, unless somebody needs high contrast.
Waiting costs little: only `trend` has colours of its own for its interface. The others follow egui's style, which the
SDK can set.

- [ ] A theme is a file with a name, light or dark as its base, and about a dozen colours. It can't bring fonts or code.
- [ ] Light, dark, and two with high contrast come along. "As the system" also follows the wish for high contrast. On
      Linux, `ashpd` can ask for it already. For macOS and Windows, a way has to be found.
- [ ] The colours reach modules in a new message. The SDK puts them into egui's style, for both versions of egui. A
      module from before ignores the message, and follows light and dark as today.
- [ ] The colours of lines in `trend` are fixed for light and dark. They have to come from the theme too.
- [ ] A test computes the contrast of text for each theme that comes along: at least 4.5 to 1, and 7 to 1 for high
      contrast.

**Gate:** a theme changes the shell and all modules at once, without a restart. A wrong file leaves the theme as it was,
and says why. A person looks at all modules with high contrast.

### Phase 23: a text editor
**State:** the tasks of both parts are done. Asked for by the project owner, for their own use. On Linux, it was tried in
a session without a screen. Its gate needs the project owner.

**First part: a text editor**
- [x] The manifest says which kinds of files a module opens, by the end of their names. A new message tells the module to
      open one. Modules from before refuse it, but they don't ask for files either.
- [x] `File/Open…` in the shell, with the system's dialog, and a submenu with recent files. If several modules open a kind
      of file, one that names it goes before one that opens all.
- [x] `File/Save as…` is a standard command, in version 1.1 of `shell.commands`.
- [x] A module `editor`, with a tab for each file. Line numbers, the current line, and a search in the file. It keeps
      line ends as they were, writes a file completely or not at all, and notices if another program changed it. Only
      UTF-8.
- [x] Measure how long a frame takes with a file of 100,000 lines. egui's text field lays out the whole text, so the
      module has a widget of its own that draws only the visible lines. With the colours, the panel takes 0.27 ms at p99 on
      the Linux computer, also while scrolling and typing.

**Second part: keys of Vim, and colours for the syntax**
- [x] Vim uses keys with Ctrl that are shortcuts of the shell, such as Ctrl+F. So a panel can say which of them it takes
      while it has the keyboard focus. This comes with each frame and not from the manifest, since it depends on an option
      of the module. All other shortcuts go on to work, such as Ctrl+S. The shell never gives away the keys that leave a
      panel: F6, F10 and `Mod+Shift+P`.
- [x] **Keys of Vim**, turned on in the options: modes, `h j k l`, `w b e`, `0 $ gg G`, counts, `i a o`, `x dd yy p`,
      `d c y` with a movement, `u`, visual mode, `/`, `:w` and `:q`. What they do is separate from egui, so that it can
      be tested without a panel. Objects such as `iw`, and `.`, came with them. A module could not close its tab, so
      `shell.commands` got the method `close_panel`.
- [x] Colours for the syntax of the usual languages, as one set for light and one for dark, as in `trend`. A table in
      `editor` says for each language what its comments, texts and keywords are. `syntect` and `tree-sitter` were not
      needed.

**Later:** rust-analyzer, as a program of its own that the module starts. Errors, going to a definition, and completion,
each as a step of its own.

| Crate | For | Licence check on 2027-01-01 |
|---|---|---|
| `egui_code_editor` 0.5 | Text field with line numbers and colours, for egui 0.38 | Accepted |
| `syntect` 5.3, `tree-sitter` 0.27 | Colours for the syntax | Accepted. The second needs a C compiler |
| `cosmic-text` 0.19 | Layout of text with an editor and keys of Vi | Accepted. It has its own way to handle fonts |
| `modalkit` 0.0.32 | Keys of Vim | **Refused**: it brings in `option-ext`, under MPL-2.0 |
| `async-lsp` 0.2, `lsp-types` 0.97 | The language server | Accepted |

**Gate:** the project owner edits a file of this repository with it, with and without the keys of Vim, and nothing is
lost if the program is closed in between.

### Phase 24: diagrams with live values
**State:** proposed. A single-line diagram shows the parts of an electrical plant, such as breakers and transformers, and
how they are connected. Here, its parts show the values of tags.

- [ ] A module `diagram`. It draws symbols and lines from a file, and colours them by values from `historian.source`. A
      click selects the tag, so that properties, charts and the menu for it work as in `tags`.
- [ ] A file format of its own, in JSON: symbols with a kind, a place and a tag, and lines between them.
- [ ] Simulated breakers for the example of bulkhead. Its simulated device only has registers that count up. Its `hmi`
      passes on whole numbers from 0 to 65535, which is enough for open and closed.
- [ ] It only shows. Switching a breaker is a command with consequences, and needs a design of its own.

**There is no standard like SVG for this**, only parts of one:

| Standard | What it has | Use here |
|---|---|---|
| IEC 61850-6 (SCL) | What a substation consists of, and how it is connected. Places only in private additions of some programs | As an import, later. `roxmltree` passes the licence check |
| IEC 61970-453 | Places of the parts of a diagram, for data in the format CIM | Too large for a demo |
| IEC 60617 | The symbols | Sold by the IEC. So the symbols are drawn anew, in the usual shapes |

Open programs make SVG from such data: PowSyBl (Java, MPL-2.0) and OpenSCD (in the browser, Apache-2.0).

**Gate:** with a node of bulkhead, a breaker that opens in the simulation opens in the diagram within a second, and the
line behind it changes its colour. A click on it leads to its chart.

### Other candidates
Not decided. The sizes are rough guesses.

| What | Why | Size |
|---|---|---|
| Common widgets for modules | Trees, tables and forms that look and behave the same in all modules, with the menu for what is selected. NetBeans has Nodes and Explorer for this, and Eclipse JFace. Here, each module builds its own | Medium |
| A toolbar | Left out of phase 21. It needs icons in bundles | Medium |
| Images and a bold font for Markdown | Pictures in the documentation of modules, and bold text that is more than a stronger colour. The first needs a way to load files from a bundle, and the second a third font in each module | Small to medium |
| `source` follows the primary | It knows one address. If that node is gone, there are no new values, although the standby has taken over. With phase 18, it can ask which node is the primary | Small |
| More commands for the cluster | Start, stop and upgrade apps, and read their logs. The admin API has all of them. Better after bulkhead has operators with fewer rights | Medium |
| A history of alarms | A list shows only how alarms are now. The recorder would write each change to Postgres, and charts could mark when an alarm was raised. Needs work in bulkhead too | Medium |
| A panel in a window of its own (phase 9) | For two monitors. Stretching the shell's window across both works so far | Medium |
| Values of apps over a connection that stays open | Wanted by the project owner in the long run. The current way brings changes within 0.2 seconds. The routes of apps in bulkhead need answers that go on, or WebSockets, first. Phase 18 does this only for the state of the cluster | Large |
| The historian on macOS and Windows | Nobody tried it there by hand. On Windows, `source` was built, and some tests of the historian fail, see `docs/WINDOWS.md`. Needs such computers | Unknown |

## 8. Tests

- **ABI:** encode/decode round trips; reject a wrong `size`, wrong `abi` or truncated message.
- **Manifest:** duplicates, missing dependencies, cycles, unknown fields.
- **Headless integration:** load real module libraries, send events, assert on state and meshes, as the
  spike did. Needs no display, so it can run on all three systems.
- **Panels of a module:** in its own directory, with the harness of the SDK. `docs/TESTING.md` says which kind of test
  is for what.
- **Harness and shell:** the same steps run in both, with one list of results.
- **Boundary safety:** the host checks index ranges, vertex byte length, texture sizes and unknown
  texture IDs before painting. Fuzz `FrameOut` decoding.
- **Manual checklist:** IME, clipboard, focus, multi-monitor. Tests can't cover these well.

## 9. After the prototype

- **Declarative UI** for settings and simple forms: the module sends a description and the host draws it.
- **A visual builder** for forms, in the long term. It would make the descriptions of the declarative UI, so that a form
  shows at once, without compiling. `egui-rad-builder` 0.2.2 (MIT) is a program of its own, which writes Rust code for
  egui 0.33. The SDK supports 0.35 and 0.38, so that code would need changes in a module. As a part of panework it is
  refused by the licence check, since it brings in egui's fonts with the one under the Ubuntu licence. It was not tried.
- **WASM modules** using the same messages, see "Other systems, and the web" below.
- **Possible rustbridge contributions:** a general host function table, a namespaced extension section in
  the bundle manifest, and a checksum-verifying `read_file`.

### Other systems, and the web
Asked by the project owner on 2026-12-31, for the long run. Nothing of this was built. The facts come from reading
rustbridge 3.2, and from compiling the crates for `wasm32-unknown-unknown`.

1. **One bundle for all systems** (small, first). The shell is one program for each system. A module does not need a
   bundle for each: one `.rbp` holds a library for each of up to seven targets, which are Linux, macOS and Windows on
   x86-64 and ARM64, and FreeBSD on x86-64. The shell picks its own already, and refuses a bundle without one.
   `cargo xtask bundle` only puts in the library for the system it runs on. Missing are builds on each system, by hand
   since there is no CI, then `rustbridge bundle combine`, and the signature after that. Each target adds the size of
   its library, about 3 to 7 MB for the modules of today. `rustbridge bundle slim` makes smaller ones for one system.
2. **Modules in WebAssembly** (large). One file for all systems, and a sandbox, so authors would not have to be
   trusted. The contract suits this, since only bytes cross the boundary: `pw-abi`, `pw-manifest` and
   `pw-rules` compile for it as they are. `panework` does not, because rustbridge brings in Tokio with its
   network part. So the SDK needs a way without rustbridge, and the shell a runtime such as `wasmtime`. This fits
   modules that only draw and ask others, such as `notes`, `tags`, `alarms` and `trend`. `source` and `cluster` need
   threads, the network and the keychain, and `scene` the GPU, so they stay native. Both kinds can be used together,
   because services are bytes too. Not known: how long a frame takes, which now has to stay under 2 ms.
3. **A client in the browser** (large). It would show one large panel, without tabs and menus. There are two ways:
   - **The modules run on a server, and the browser only draws.** What it needs is what crosses the boundary today:
     input in, meshes and textures out. The tests already run modules without a window. All modules could be used as
     they are, except for the GPU canvas. It costs a set of modules for each user, a connection that stays open,
     a login, and a delay for each key press. Not known: how much data that is.
   - **Everything runs in the browser.** egui can do that, but native modules can't, so this needs step 2 first. A
     browser can't open connections to Postgres, or use the pinned keys of bulkhead's admin API. So data would have to
     come over HTTP, for example from an app on bulkhead.

   The first way is the better one to try, since it needs nothing of step 2. A trial could be small: one panel of
   `trend` over a WebSocket, to measure the data and the delay before deciding.

### Low priority
Possible, but not needed by the historian. The sizes are rough guesses.

| What | What it takes | Size |
|---|---|---|
| **Printing** | First a PDF: a module writes it (`krilla`, licence accepted) and saves it with the dialog of phase 11. The user prints it from the system's viewer. A print dialog in the shell would be separate work for each system, see `docs/NETBEANS.md` | PDF small, dialog medium |
| **Screen readers** | A possible addition if somebody needs it. Two new messages: one gets the description of a panel's widgets, which egui makes already, and one passes clicks and the focus back. The contract needs a format of its own for that. The shell checks the descriptions, adds them to its own, and keeps the focus in step, which is the hardest part. Modules are built again, and some add a little: which row of `tags` is selected, rows and columns of `table`, and a sentence for a chart or a diagram. A person has to try it with a screen reader on each system. `FINDINGS.md` has what was tried | Medium |
| Themes | See phase 22 | Medium |
| A login, and modules for each operator | Only when somebody needs it | Medium |
| Crash reports | Saved as a file. Sending them needs a server | Small |
| Splash screen | Name and icon while modules load. Useful only if starting is slow | Small |
| Scripting | As a module. `mlua` passes the licence check, `rhai` doesn't. Commands have no arguments, so scripts could do little at first | Medium |
| Updates from a server | Updates from a folder come first, see "Order of work". Signatures are checked already. Missing are a list of versions on a server, the download, and replacing bundles at the next start | Large |

### Not planned
- **Unloading or replacing modules while running.** rustbridge advises against it: a thread that still runs the removed
  code would crash the shell.
- **Web pages in panels.** `wry` shows a page as a window of the system, which can't be handed over as meshes, and on
  Wayland can't be placed in a window of winit. A prototype showed pages in windows of their own instead. The project
  owner decided on 2027-01-01 that the browser does that as well. Engines that draw into a picture would fit into a
  panel: Servo or Chromium. A module could bring one along, without a change to the shell. `FINDINGS.md` has the details.
- **A virtual file system.** It would be a large interface that nothing here needs. A module can offer files as a
  service.

## 10. Implementation notes from the spike

- Module side, per frame: build `RawInput`; set `native_pixels_per_point` on the root viewport;
  `ctx.run_ui(...)`; then `ctx.tessellate(shapes, pixels_per_point)`.
- `textures_delta.set` changed type between egui 0.35 (a `Vec`) and 0.38 (a map holding several patches
  per texture). This belongs in the SDK's version-specific files.
- egui 0.38 can panic if a `TexturesDelta` is dropped unapplied. Headless tests should call
  `FullOutput::drop_without_applying_deltas()`.
- Host side: `ctx.load_texture` for a full image, `TextureHandle::set_partial` for a patch, then
  `Shape::Mesh` painted with the clip rect moved to the panel's position.
- "No repaint needed" arrives as `Duration::MAX`. Convert it to `None`, not a large number.
- The entry macro needs `pub use rustbridge::ffi_exports::*;` at the end of the module's `lib.rs`.
- The OS normally maps a library file only once per process, so loading it twice shares its statics and
  thread-locals. Tests that need two copies should copy the file first, as the spike did.
- rustbridge 3.2 and egui 0.38 both need Rust 1.95 or later.

## 11. Open questions

Defaults apply unless changed.

1. **Who writes modules?** Decided: the project owner or people they trust. Untrusted authors would
   favour WASM and change the design.
2. **Where should the project live?** Decided: on GitHub, as <https://github.com/jrobhoward/panework>.
3. **Are the OFL and Ubuntu font licences acceptable?** Decided on 2027-01-01: OFL-1.1 for font files only, and not the
   Ubuntu licence. So egui's `default_fonts` stay off, since one of them is under it. The shell and the SDK have
   Roboto 2.138 (Apache-2.0) and JetBrains Mono 2.304 (OFL-1.1). Neither has Japanese characters.
4. **Do modules need GPU or OpenGL content?** Decided: yes, with `wgpu`, since phase 8. The shell can still run on
   OpenGL, but modules can't draw with the GPU then.
5. **Is accessibility required?** Decided on 2027-01-01: not now. It is a possible addition with low priority, see
   section 9.
6. **May small additions go into rustbridge?** Default: not needed; keep it unmodified.
7. **Should accessibility use a change of `abi`?** The plan was to do both at once, so that modules break only once. But
   it probably needs no such change: older modules can refuse the new messages, as with those of phase 7. That comes
   from reading the code, and was not built. So it can wait without a cost for modules.
8. **When does the repository become public?** Done: it is public since 2027-01-01 at the latest. The `README.md` says
   that it is a research project without support.
9. **Do operators share an account of the operating system?** Decided on 2026-12-31: no, each has one of their own. The
   shell keeps its data with the account, so each has their own layouts already, and nothing is asked at the start.
