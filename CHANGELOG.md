# Changelog

Notable changes to panework. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## Unreleased

### Changed

- The project is called panework. It was modshell before. The SDK is the crate `panework`, the program is `pw-shell`, and
  the other crates have the prefix `pw-`. The IDs of the modules start with `pw.` instead of `modshell.`.
  The shell does not look for data that was saved under the old name, and the password of the historian's database has
  to be entered again.

- The module contract has version 2. Modules have to be built again, with `"abi": 2` in their `module.json`. The shell
  refuses others, and says whether the module or the shell is too old. New kinds of input can be added from now on without
  such a change.
- A service learns which module calls it, with `Request::caller`. In tests, `Harness::set_caller` chooses one.
- Touch screens work in panels, with several fingers. A chart can be zoomed with two. So can it with a touchpad on macOS.
  In tests, `TestPanel::pinch_at` does that.
- A long touch opens the menu for what is selected, as a right click does.
- If a module is there in several versions, the newest is used, and not the one whose file name comes first. The older
  ones are no problem any more.
- Modules learn the place of a key on the keyboard, whether scrolling begins or ends, and which part of an unfinished text
  an input method is converting. An input method is told when a field is for a password, with egui 0.38, and gives up its
  unfinished text when the user clicks elsewhere.

### Added

- `pw-shell`: the shell. It finds module bundles in a directory and builds its menus and tabs from
  their manifests. A module is loaded when it is first used. Tabs can be dragged, resized, closed and
  opened again. F6 and Shift+F6 move the keyboard focus between panels. A Problems menu says which
  modules can't be used, and why. With `--trusted-key`, only bundles signed with that key are used.
  The layout and the data of modules are saved, in the usual place for application data or in the
  directory given with `--state`.
- `pw-abi`: the message IDs, frame types and host function table shared by the shell and its
  modules.
- `pw-manifest`: the `module.json` format, with validation and dependency order.
- `pw-rules`: what the shell allows its modules, such as how many dialogs and tasks. Tests of modules use it too.
- `pw-host`: finds and loads modules, and shows their panels.
- `panework`: what modules are built with, on egui 0.38 or 0.35.
- `pw-fonts`: Roboto (Apache-2.0) and, for monospaced text, JetBrains Mono (OFL-1.1), for the shell and the SDK. Modules
  get the second one with egui's `monospace` and `code`. It also has arrows and the lines of boxes, for all text.
- `notes`: a module with a list of notes and an editor. Other modules can read and select notes through
  its service `notes.store`.
- `search`: a module on egui 0.35 that searches the notes and opens them.
- `crashy`: a module that fails on purpose, to see how the shell copes.
- Modules can call each other's services and run each other's commands. A module can report that its service
  changed, and the modules that use it are told. `search` uses this instead of asking in every frame.
- Modules share one selection. `notes` says which note is selected, and `search` highlights it.
- Commands can need a selected item, and their menu items are disabled without one. `notes` has the first,
  `File/Delete note`. The last note can be deleted too.
- A panel is drawn again only if something can have changed in it. Otherwise the shell shows its last frame.
- The Problems menu names panels that are often slow.
- Items can be dragged from one panel to another, also between modules. A note dragged from `search` to the
  editor of `notes` adds its text there.
- On macOS, files can be dragged from the desktop to panels. `notes` adds the contents of text files.
- On macOS, Linux and Windows, modules can draw with the GPU in a part of their panel, with a wgpu version of their own.
  This is the feature `wgpu` of `panework`. On Linux it needs Vulkan 1.3, and on Windows Direct3D 12,
  which the shell uses there by default. `scene` is a module that draws in 3D.
- A panel can be open several times, if its manifest says so with `many`. Modules open the copies, and set the title of a
  tab and a mark for changes that are not saved. The shell asks before it closes such a tab, or itself: save, discard or
  cancel. Copies are open again after a restart. Modules are told when a copy or the shell closes.
- `File/Open note in a tab`, or a double click on a note, opens it in a tab of its own.
- A service can answer later, for example when a thread is done. The caller gets an error if the other module fails.
- The shell provides the service `shell.dialogs`. Modules can show a message, ask a question, and let the user choose a
  file in the system's dialog. Everything else goes on meanwhile. The dialogs of a module that fails vanish.
- `File/Save note as text file…`. `notes` and `crashy` need a shell with `shell.dialogs` now.
- The shell has a status bar and provides the service `shell.status`. Modules can set the text of the bar, show how far a
  long task is, with a button to cancel it, and show notifications. `notes` says there where a text file was saved, and
  needs this service now, like `crashy`.
- Commands can have a keyboard shortcut, such as `Mod+Shift+S`, which the menus show. `Mod` is Command on macOS and Ctrl
  elsewhere. New: Ctrl+N makes a note, Ctrl+O opens the selected one in a tab, Ctrl+Shift+S saves it as a text file, and
  Ctrl+Shift+F leads to the search. The Problems menu names commands that can't have their shortcut.
- The menus have Save, Undo, Redo and Find, with the usual keys. They are for the panel that the user works in. With the
  service `shell.commands`, a module says which of them a panel can do. `notes` can save, undo and redo, and Find leads to
  the field of `search`. If a panel can't be saved, a notification says why. The item of `search` is now called
  `Edit/Search notes`. `notes`, `search` and `crashy` need this service.
- `File/Close`, or Ctrl+F4 (Command+W on macOS), closes the tab that is used. `File/Exit`, or Ctrl+Q, ends the program.
  On macOS, it is called Quit. Both ask if changes are not saved. No module can have the shortcut `Mod+F4` any more.
- Modules can open files that the user chooses. The manifest lists the kinds of files under `files`, and the SDK calls
  `UiModule::open_file`. In tests, `Harness::open_file` does that.
- `File/Open…`, or Ctrl+O, lets the user choose a file, which opens in a module. `File/Open recent` has the last ten. They
  are only there if a module opens files. No module can have Ctrl+O as a shortcut any more, so `notes` has none for opening
  a note in a tab. The search for commands and a double click still do that.
- `File/Save as…`, or Ctrl+Shift+S, for panels that offer it with the new `StandardCommand::SaveAs`. It is in version 1.1
  of `shell.commands`. `File/Save note as text file…` has no shortcut any more, since a note stays a note.
- A panel can have keys of its own that are shortcuts elsewhere, such as Ctrl+F in an editor with the keys of Vim. It
  takes them with `Host::take_keys` while it has the keyboard. F6, F10 and Ctrl+Shift+P stay with the shell. In tests,
  `TestPanel::takes` tells which ones a panel takes.
- A module can close the tab of a panel of its own with `Host::close_panel`, in version 1.2 of `shell.commands`. The shell
  asks first if there are changes that are not saved, as if the user had closed it.
- `editor`: an editor for text files in UTF-8, with line numbers and a tab for each file. It draws only the lines that can
  be seen. Files are written completely or not at all, keep the line ends of Windows, and are open again after a restart.
  If another program changes a file, the editor shows the new text. If there are changes that are not saved, the user
  chooses, and saving asks first. `Edit/Find` searches in the file. A page in the options has the size of the text, the
  width of a tab, and the keys of Vim, with visual mode, searching, `:w` and `:q`. Comments, texts and
  keywords have colours in 21 kinds of files, such as Rust, TOML, Markdown, Python and C.
- `Edit` has Cut, Copy, Paste and Select all. A right click in a text field opens a menu with the same.
- `File/New` is a submenu at the top of the menu, with what modules can make: a note or a chart.
- `View` has Larger, Smaller and Normal size, and Full screen with F11. No module can have that key any more.
- `Help/Documentation`, or F1, opens a window with texts: one about the window itself, and those that modules bring as
  Markdown files in their bundles, listed under `docs` in the manifest. No module is loaded for that. `notes` and `trend`
  have one. No module can have F1 as a shortcut any more.
- `Help/Keyboard shortcuts` lists all of them.
- `Tools/Modules…` lists all modules that were found, with their files, what they add, and whether they are loaded. Each
  can be turned off and on again, which counts from the next start. If others need it, the page names them first. The
  panels of a module that is off keep their places. If a module is in two files, the user chooses one. The same
  goes for a shortcut that several commands want.
- `program.json` can name modules that are off until the user turns them on, with `off`. Without this file, `crashy` is
  off. So its entries are not in the menus any more.
- F10 opens the menus from the keyboard. Ctrl+Shift+P (Command on macOS), or `Help/Find command…`, finds a command or a
  panel by its name and runs it. No module can have these keys. A note that is opened in a tab can be typed into at once.
- `Tools/Options…`, or Ctrl+Comma (Command on macOS), opens a window with options: light, dark or as the system, and the
  size of the interface. Both are saved. On Linux, the desktop is asked whether it is light or dark.
- Modules can add pages to that window, with `settings` in the manifest. They are drawn like panels. `Host::show_panel`
  opens the window at such a page. `notes` has a page for the size of the text, and `search` one for upper and lower
  case.
- A file `program.json` beside the shell, or the one given with `--program`, says what the program is called, and which
  icon and directory for data it has. `Help/About` shows that and the modules.
- The window has the size that it had when the program ended, and is maximized if it was. Floating panels stay where
  they were. Before, the window always started with the same size, and floating panels outside of it were moved.
- Panels can be minimized, with the triangle beside their tabs, with `View/Minimize`, or in the menu of a tab. They wait
  in a strip at the bottom of the window. A click on a name there brings a panel back to where it was, also after the
  program was started again. A right click offers to close it. Tabs that are together are minimized together. So is a
  floating window with all that is in it. Before, the triangle folded a panel where it was.
- Layouts can be saved under a name, with `View/Layouts/Manage layouts…`, and are then in the same menu and in the
  search for commands. Each has the open and the minimized panels, their places, and the size of the window. The program
  starts with one of them, or as it was left. Copies of panels that only another layout has are hidden, and not closed.
- A right click on a note, a tag or a chart opens a menu with the commands that all modules have for it. The shell draws
  it, so it can reach beyond the panel. Shift+F10 and the Menu key open it too. A module asks for the menu with
  `Host::show_context_menu`, and manifests list their commands in `context_menus`, by the kind of item. The harness has
  `right_click`, `menu` and `choose` for tests of it.
- `View/Properties` is a panel of the shell that shows what modules know about the selected item. They list their pages
  for that in the manifest, as `properties`, by the kind of item. The user chooses if there are several. Menus for what
  is selected lead there too. The harness has `properties_pages`.
- The unit and the description of a tag can be changed there, if the values come from Postgres and the options allow it.
  The start and the end of a chart can be typed in there.
- Links in panels open in the browser of the system. Addresses other than `http`, `https` and `mailto`, such as those of
  files, are refused.
- `panework::markdown`, with the feature `markdown`, or `markdown-035` for egui 0.35: a module can show texts in
  Markdown, such as its documentation. Lists and quotes can be nested 32 times. They can have headings, lists, tables, notes, code and links. Code is monospaced.
  Images are not shown.
- `View/Reset layout` puts all panels back to where they are at the first start. Copies of panels stay open.
- `historian-data`: what the modules of a data historian say to each other, as a library for them.
- `table`: a module that shows the values of the chart that was used last as numbers, and saves them as a CSV file. If
  the chart follows the current time, so does the table.
- `trend`: a module that shows the values of tags as charts, with a time axis in local time. A chart takes tags that are
  dropped on it, 8 at most. The wheel zooms, dragging moves the chart, and the values at the pointer are shown above
  it. A chart can be duplicated. With "Now" turned on, it follows the current time. Charts are still there when the
  program starts again. `Help/Charts` explains them.
- `tags`: a module that shows the tags of the historian as a tree, with a search. What is selected there is the shell's
  selection, and can be dragged to other panels. A double click opens a chart.
- `source`: a module with the values of the historian. They are those of a plant that does not exist, or come from a
  Postgres database, which the user chooses on its page in the options. They are reduced to the lowest and highest for
  each point of a chart. If the connection to the database is lost, it says so and tries again. Its password is kept in
  the keychain of the system, and the connection can be encrypted. `docs/POSTGRES.md` has the tables, and a tool that
  fills them with made-up values.
- `alarms`: a module that lists the alarms of a node of bulkhead, and acknowledges them. It starts with the shell. The
  status line says how many wait for that, and a notification tells of each alarm that is raised, also if the panel was
  never open. If the node can't be reached, `source` says so.
- `source` can also follow the current values of a node of bulkhead, over HTTP. They go on after the stored ones, with a
  gap while the node or a device is away. `docs/BULKHEAD.md` has more.
- A module with `"start": true` in its manifest is loaded soon after the shell has started, without being used. This is
  for modules that watch something and tell the user about it.
- `cluster`: a module that keeps a connection to each node of a cluster of bulkhead, and tells other modules how they
  are. It says when a node is gone or back, and when another one is the primary. It reads the contacts file of
  `bulkhead shell`, which is chosen on its page in the options. Building it needs Rust 1.99.
- `topology`: a panel with the nodes of a cluster of bulkhead. It shows which one is the primary, who hears whom, how
  far the standby is behind, the apps of each node, and the last events. The primary can hand over to the standby, after
  a question.
- `cluster-data`: what the modules for a cluster say to each other, as a library for them.
- `pw-service`: describes the methods of services with the types of requests and answers. The SDK turns these into bytes
  and back, both for the module that calls a service and for the one that provides it. The ID of a request knows the type
  of its answer, also for dialogs and tasks. Bundles from before still work, but the source of modules has to be adapted.
- `UiModule::serve` is the one place for the services of a module, whether it answers at once or later.
- `notes-data`: what the module `notes` says to others, as a library for them.
- After `Waker::wake`, which any thread can call, a module is called even if none of its panels can be seen.
- `panework::testing`, with the feature `testing`: a harness with which a module tests its panels in its own
  directory, without the shell, a library or a window. Widgets are found by their text. The test answers for other
  modules and dialogs, waits for threads, and finds panels that show something old. `docs/TESTING.md` has more.
- The shell draws with wgpu. `--renderer opengl` goes back to OpenGL, where modules can't use the GPU.
- `cargo xtask bundle` bundles the modules. `cargo xtask run` also opens them in the shell. `cargo xtask check` runs the project's checks.
- `cargo xtask measure` measures frame times, memory and startup. With the name of a database, it measures how long the
  charts of the historian wait for new values. `FINDINGS.md` has the results, and what the prototype showed.
