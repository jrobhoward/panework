# First run on Linux

A guide for the first trial on Linux, with a checklist. As of 2026-12-30, panework builds on one computer with
Ubuntu 26.04, the tests pass there, and the window opens. `FINDINGS.md` has the details. **Nobody has gone through the
checklist below yet.** The package names come from reading the dependencies, for Debian and Ubuntu.

A computer with a desktop is best. In a virtual machine, frame times say little, and graphics may fail for
reasons of its own.

## Preparation

A C compiler and git, for building:

```bash
sudo apt-get install -y build-essential git
```

The build links no graphics or window libraries. The shell opens them when it starts. A desktop has most of them:

```bash
sudo apt-get install -y libxkbcommon0 libxkbcommon-x11-0 libwayland-client0 libwayland-egl1 \
    libegl1 libgl1 libx11-6 libx11-xcb1 libxcursor1 libxi6 libxrandr2 libvulkan1 mesa-vulkan-drivers
```

The dialogs for files come from the desktop, by way of `xdg-desktop-portal`. Desktops bring it along, with a part of
their own such as `xdg-desktop-portal-kde`, `-gnome` or `-gtk`.

Rust from <https://rustup.rs>, then the older version and the tools that the checks use:

```bash
rustup toolchain install stable --component clippy --component rustfmt
rustup toolchain install 1.95 --profile minimal
cargo install --locked rustbridge-cli cargo-deny
```

## Without a window

These work without a desktop too, for example over SSH. Each builds on the one before.

```bash
cargo build --workspace                  # does it link?
cargo test --workspace --locked          # do modules load as .so files, on two egui versions?
cargo xtask check                        # everything, in the modules too
cargo xtask measure                      # frame times, memory and startup; about a minute
```

Some tests draw with the GPU, and fail without a Vulkan driver. Mesa's `llvmpipe` is enough, which draws with the
processor. It is part of `mesa-vulkan-drivers`.

### Vulkan's validation layers

They find mistakes that don't show in the picture, so run them after changes to canvases or to a wgpu version:

```bash
sudo apt-get install -y vulkan-validationlayers
export VK_LOADER_LAYERS_ENABLE=VK_LAYER_KHRONOS_validation VK_KHRONOS_VALIDATION_VALIDATE_SYNC=1
export VK_KHRONOS_VALIDATION_DEBUG_ACTION=VK_DBG_LAYER_ACTION_LOG_MSG
export VK_KHRONOS_VALIDATION_LOG_FILENAME=/tmp/vulkan.txt
cargo test -p pw-host --locked canvas
cargo xtask run                                           # and open Tools/3D scene
```

`VUID-StandaloneSpirv-None-10684` is known. It comes from a shader of the shell's egui or wgpu, and appears without
modules too. `VK_LOADER_DRIVERS_SELECT='*lvp*'` picks `llvmpipe` instead of the graphics card.

## With a window

```bash
cargo xtask run                                                           # what the desktop uses
target/release/pw-shell target/modules                                    # the same, without building
env -u WAYLAND_DISPLAY target/release/pw-shell target/modules             # X11, also on a Wayland desktop
target/release/pw-shell --renderer opengl target/modules                  # without wgpu
WGPU_BACKEND=vulkan target/release/pw-shell target/modules                # wgpu, only with Vulkan
```

`echo $XDG_SESSION_TYPE` tells whether the desktop runs on Wayland or X11. `--state <directory>` keeps a trial
apart from saved notes.

The steps with the test module need `pw.crashy` turned on in `Tools/Modules…`, and the program started again. Without that,
its entries are not in the menus.

| # | Check | Wayland | X11 |
|---|---|---|---|
| 1 | The window opens, with a title bar. Text is sharp. Which renderer does the log name? | | |
| 2 | The window can be moved, resized, maximized and closed. Closing it leaves no error in the terminal | | |
| 3 | Typing in `notes` works, with accents such as é, and with Shift, arrows, Home and End | | |
| 4 | Ctrl+C, Ctrl+X and Ctrl+V work inside `notes`, and to and from another program | | |
| 5 | `Edit/Find` opens `search`, and a click on a result selects the note. `Tools/3D scene` opens `scene` | | |
| 6 | The wheel and a touchpad scroll, at a sensible speed | | |
| 7 | Tabs can be dragged, docked elsewhere and moved into a window of their own | | |
| 8 | A search result can be dragged to the editor. Escape cancels a drag | | |
| 9 | `Tools/Crash the test module` stops only that panel | | |
| 10 | Notes and layout are there again after a restart | | |
| 11 | With another scaling of the desktop, such as 150%, everything has the right size and stays sharp | | |
| 12 | The window looks right after it moves between monitors with different scaling | | |
| 13 | 1 to 5 again with `--renderer opengl` | | |
| 14 | `File/Open note in a tab`, or a double click in the list, opens a note in a tab. Two such tabs fit side by side | | |
| 15 | A change in one marks its tab with `*`. Closing that tab asks. Cancel, Discard and Save do what they say, also with Tab, Enter and Escape | | |
| 16 | Closing the window with a changed note asks too, and names the note. So does closing it from the taskbar | | |
| 17 | After a restart, both tabs are there, with their titles and saved texts | | |
| 18 | `File/Save note as text file…` opens the desktop's dialog, above the window, with a name. The file has the note's text. The dialog asks before it replaces a file | | |
| 19 | While that dialog is open, other notes can be edited. Cancel leaves everything as it was | | |
| 20 | `Tools/Let the test module ask something` shows a question. It can be moved, answered with the mouse, with Tab and Enter, and closed with Escape. Other panels go on | | |
| 21 | `Tools/Let the test module choose a file…`, then `Tools/Crash the test module`: the dialog vanishes. The same with the question | | |
| 22 | After a note was saved as a text file, the status bar says where. A long path is cut off, and the window stays as wide as it was | | |
| 23 | `Tools/Let the test module work for 10 seconds` shows progress in the status bar. Meanwhile, a note can be edited without a pause | | |
| 24 | The same again, with a click on Cancel: the task goes away soon, and the keyboard is back in the note. Started twice, a menu "2 tasks" lists both | | |
| 25 | The same again, then `Tools/Crash the test module`: the task vanishes | | |
| 26 | `Tools/Let the test module notify` shows a notification for 8 seconds, or longer while the pointer is on it. `Tools/Let the test module warn` shows one that stays until it is closed | | |
| 27 | Without the mouse: Ctrl+N makes a note, and what is typed next goes there. Ctrl+Shift+F leads to the search field | | |
| 28 | The File and Edit menus show these shortcuts. Characters that need AltGr can still be typed, if the keyboard has any | | |
| 29 | A note in a tab of its own: Ctrl+S saves it, and the mark on the tab goes away. With two such tabs, only the one with the keyboard is saved | | |
| 30 | Ctrl+Z, also held down, and Ctrl+Shift+Z or Ctrl+Y undo and redo in a note. `Edit/Undo` and `Edit/Redo` do the same, and typing goes on in the note afterwards | | |
| 31 | In the search panel, Ctrl+F leads to its field. Menu items are grey if the panel can't do them | | |
| 32 | While typing in a note, F10 opens the menus. The arrow keys, Enter and Escape work in them, also with the mouse resting on the menu bar. Afterwards, typing goes on in the note | | |
| 33 | Ctrl+Shift+P opens the search for commands. "undo" and Enter undo in the note that was used before. Escape leads back to it | | |
| 34 | The gate of phase 12: write a note, open it in a tab, change and save it, and find it with the search panel, all without the mouse | | |
| 35 | `View/Tags` opens a tree on the left. "Find a tag" shows only what matches. A double click on a tag opens a chart with it | | |
| 36 | Ctrl+T opens a new chart. Tags and folders can be dragged from the tree to it, and the chart shows a frame before they are dropped | | |
| 37 | The wheel zooms at the pointer, dragging moves the chart, and the buttons above it choose the time range. The lines follow without flickering, and nothing stands still, also with 30 days | | |
| 38 | The values above the chart are those at the pointer. The times are in the local time zone | | |
| 39 | Two charts side by side, each with a time range of its own. `File/Duplicate chart` copies the one that was clicked last | | |
| 40 | `View/Values` opens a table at the bottom, with the values of the chart that was clicked last | | |
| 41 | "Save as CSV…" saves them, a notification says how many rows there are, and a spreadsheet can open the file | | |
| 42 | The gate of phase 13: after a restart, the charts are there with their tags and time ranges | | |
| 43 | Ctrl+Comma or `Tools/Options…` opens the options. "Light" and "Dark" change the shell and all panels at once, also `scene` and the charts. "As the system" follows the desktop, also when that changes meanwhile | | |
| 44 | "Larger" and "Smaller" change the size of everything. Text stays sharp, and the window with options stays usable | | |
| 45 | The page "Notes" sets the size of the text in notes, which changes in the panel at once. The page "Search" sets whether upper and lower case letters are different, and the results follow | | |
| 46 | `Tools/Let the test module open its settings`, and then "Crash" in the page: the page says so. The other pages, the notes and the menus go on | | |
| 47 | The options can be moved and resized, and the panels used while they are open. Escape closes them, and typing goes on in the panel from before. F6 leads there and into a page | | |
| 48 | Panels dragged around, then `View/Reset layout`: they are where they were at the first start. A note in a tab of its own stays open | | |
| 49 | `target/release/pw-shell --program programs/historian/program.json target/modules` has the title Historian, an icon in `Help/About`, and none of the notes from before. On X11, the desktop shows the icon too | | |
| 50 | The gate of phase 14: after a restart, the colors, the size and the settings on both pages are as they were | | |
| 51 | A database filled as in `POSTGRES.md`, with `follow` in another terminal. In the options, the page "Historian" with "A Postgres database", the server `/var/run/postgresql` and "Connect" says "Connected.", and `View/Tags` lists ten tags below `Trial` | | |
| 52 | The first half of the gate of phase 15: charts of these tags follow the wheel and the buttons in under a second, also with 30 days | | |
| 53 | The second half: `sudo systemctl stop postgresql` while a chart is open. The chart keeps its lines, the status line says why there are no new ones, and the window reacts as before. After `sudo systemctl start postgresql`, both go on without help within 30 seconds | | |
| 54 | A user with a password (`createuser --pwprompt reader`, the rights as in `POSTGRES.md`) and the server `localhost`: without the password, the page says that it is missing. With it, there is a connection, and after a restart too. The keychain of the desktop has an entry "panework historian" | | |
| 55 | A wrong name of the server, a wrong port and a wrong database: the page says what is wrong, and nothing else is disturbed. Back on "A made-up plant", the charts show the calculated values again | | |
| 56 | A node of bulkhead as in `BULKHEAD.md`. In the options, on the page "Historian", its address and "Connect to bulkhead" lead to "Connected.", and `View/Tags` has a folder `pump-1` | | |
| 57 | A chart with `pump-1/holding/0`, and "Now" turned on: the line grows to the right without flickering. "+" and the wheel keep its end at the edge. Dragging the chart turns "Now" off, and the chart stands still | | |
| 58 | The node is stopped for a while: the status line says so, and the line ends. When the node is back, the line goes on after a gap | | |
| 59 | `View/Alarms` lists the alarms. A value of 200 in the second register raises `pump-1-pressure` within about a second, and the status line counts it. "Acknowledge" changes its state, and nothing moves while the pointer is there | | |
| 60 | The gate of phase 17, with the app `recorder` and "A Postgres database" turned on too: a new value of the second register is a step in an open chart. After a restart of panework, the chart still has it, and a gap for the time without the node | | |
| 61 | Three nodes as in `CLUSTER.md`. In the options, on the page "Cluster", their contacts file and "Connect" lead to three times "Connected". `View/Topology` shows a primary, a standby and a witness, with solid lines between them, light and dark | | |
| 62 | The first node is killed while the view is closed: within about four seconds, notifications say that `alpha` is gone and that `beta` is the primary. The view shows the same, and `counter` runs on `beta` | | |
| 63 | The first node is started again: a notification says that it is back, and within about ten seconds the view shows it as the standby | | |
| 64 | "Switch over…" asks first. "Cancel" changes nothing. "Hand over" makes `alpha` the primary within a second | | |
| 65 | The gate of phase 18: after a restart of panework with the view closed, killing a node still leads to a notification. While nothing changes, `top` shows no work of panework | | |
| 66 | The window resized, then closed and started again: it has the same size. The same with the window stretched across two monitors, and with a floating panel on the second one | | |
| 67 | The window maximized, closed and started again: it is maximized. "Restore" in the title bar gives the size from before | | |
| 68 | The window as wide as two monitors, closed, one monitor turned off, started again: it fits on the one that is left | | |
| 69 | The triangle beside the tabs of a floating panel: its name is in a strip at the bottom. A click on it brings the panel back to where it was, in the same size. The same with the program closed and started in between | | |
| 70 | The same with several docked panels, brought back in another order: all are where they were | | |
| 71 | `View/Minimize`, and "Minimize" after a right click on a tab. Then only with the keyboard: F6 until no panel has the focus, Tab to the strip, Enter | | |
| 72 | `View/Layouts/Manage layouts…`: the arrangement saved under a name, then panels moved, minimized and closed, and the window resized. With the name in `View/Layouts`, everything is back | | |
| 73 | Two layouts with different charts: each shows its own, with their content. A chart that is in none of them is in the strip | | |
| 74 | One of them chosen under "Start the program with", and the program started again: it starts with that one, in its size | | |
| 75 | A right click on a tag near the edge of a small floating panel: the tag is selected, and a menu with "New chart" reaches beyond the panel. Choosing it opens the chart. A right click on a folder with several tags opens a chart with all of them | | |
| 76 | A right click on a note offers to open, save and delete it, and one on a chart offers "Duplicate chart" and "Save values as CSV". Escape and a click beside the menu close it | | |
| 77 | The same without the mouse: a tag selected with the arrow keys, Shift+F10 or the Menu key, Down, Enter. After Escape, the arrow keys lead through the tags again | | |
| 78 | `View/Properties`, then a click on a tag: the panel at the right has its unit and description. After a click on a chart, it has the start and the end instead. A right click on either offers "Properties" too | | |
| 79 | With a database, and the setting for it turned on: a new unit, then a click on another tag without Enter. The chart shows the unit, and the first tag still has it after a restart | | |
| 80 | The start and the end of a chart typed in, such as `14:05` and a whole date with a time. With a start after the end, the panel says what is wrong | | |
| 81 | A chart with "Now" turned on, and `File/Save values as CSV…` closed again: the table goes on with the chart, at its last row. Scrolled up, its rows stay in place while new ones come in | | |
| 82 | A node with alarms (`BULKHEAD.md`), and the program started with the panel of the alarms closed: a new alarm leads to a notification | | |
| 83 | `Tools/Modules…`, `pw.crashy` turned on, the shell started again. `View/Crashy`, then "Open a web page": the browser opens it, and comes to the front. "Open a file, which is refused" does nothing | | |
| 84 | `Help/Charts`: a panel at the right explains the charts, with headings and lists. Code such as `File/New/Chart` is in a font of its own. It can be read in dark and in light, and its lines wrap when the panel gets narrower | | |
| 85 | A right click in a text field, such as the one of a note: a menu has Cut, Copy, Paste and Select all. What was selected stays selected, and can be pasted into another program | | |
| 86 | `File/New/Note`, then `File/Close` or Ctrl+F4: the tab that was used closes, and typing goes on in the next one. `File/Exit` or Ctrl+Q ends the program. With a note changed in a tab of its own, both ask first | | |
| 87 | `View/Larger`, `View/Smaller` and `View/Normal size`. F11 gives the window the whole screen, and takes it back | | |
| 88 | F1 opens the documentation, with "The window", "Notes" and "Charts" in the list. Page down, Escape, and a click into the text before either of them. The window stays open while a panel is used | | |
| 89 | `Help/Keyboard shortcuts` lists all of them, and the arrow keys move the list | | |
| 90 | `Tools/Modules…`, `pw.notes` turned off: the page says that `pw.search` needs it. After a restart, neither is in the menus. Turned on again and restarted, both panels are where they were | | |
| 91 | All entries that `CONVENTIONS.md` calls there are found, with the mouse, and with F10 and the arrow keys | | |
| 92 | With a touch screen: two fingers apart and together zoom a chart, one finger moves it. A finger that stays on it opens a menu, which stays when the finger is lifted | | |
| 93 | A bundle with `"abi": 1` in its `module.json`, in the directory of the modules: "Problems" says that it has to be built again, and the other modules work | | |
| 94 | `File/Open…` opens the desktop's dialog. A chosen text file opens in a tab, with line numbers and colours. `File/Open recent` has it afterwards. `File/Save as…` saves it with another name, and the tab has that one then | | |
| 95 | The gate of phase 23: a file of this repository is edited and saved with Ctrl+S. `git diff` shows only what was changed. With changes that are not saved, closing the tab and the program both ask. After a restart, the files are open again, with their cursors | | |
| 96 | While a file is open, another program changes it, such as `git checkout`: the tab shows the new text. With changes of its own, a line above the text says so, and saving asks | | |
| 97 | `Edit/Find` marks the matches, and Enter goes from one to the next. The wheel, a touchpad and dragging select and scroll without flickering, and the numbers stay beside their lines | | |
| 98 | `Tools/Options…`, page "Text editor": the size of the text and the width of a tab change at once. With "Keys of Vim", the gate of phase 23 again with these keys: `dd`, `ciw`, `.`, `u`, `v`, `/`, `:w` and `:q`. Ctrl+F goes on by a page, and F6, F10 and Ctrl+Shift+P still belong to the program | | |

## What is known not to work

- Files dropped from the desktop are ignored.
- `scene` says that it can't draw if the graphics driver is older than Vulkan 1.3, or with `--renderer opengl`.
- On Wayland, desktops that leave title bars to the application, such as GNOME, may show none.
- Japanese and other characters outside Latin, Greek and Cyrillic show as boxes, so input methods can't be judged
  yet.

`GAPS.md` has the rest.

## If something fails

- **A module does not load, with "failed to map segment" or "operation not permitted".** Modules are unpacked to
  the temporary directory, and some systems don't let code run from `/tmp`. `TMPDIR=<another directory>` before the
  command helps.
- **The window does not open.** The log says why. The other renderer and X11, as above, show which part it is.
- **"Disk quota exceeded" in the tests.** Each test copies the modules to the temporary directory, and a debug build of
  one has 140 to 290 MB. Some systems limit how much a user can keep in `/tmp`. `mkdir -p target/tmp` and
  `TMPDIR=$PWD/target/tmp` before the command put them on the disk.
- **"Too many open files".** `ulimit -n 4096` raises the limit for that terminal.

## What to write down

For each run: the distribution and its version, the desktop, Wayland or X11, the graphics card and driver, the
renderer, and what failed, with the output of the terminal. For `cargo xtask measure`, also the processor. Results go
to `FINDINGS.md`, and new limits to `GAPS.md`.
