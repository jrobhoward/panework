# Findings

What the prototype showed against the success criteria in `PLAN.md`. Written on 2026-12-30. The verdict and the criteria
were brought up to date on 2027-01-01.

## Verdict

**Go on macOS. Promising on Linux**, where the tests pass, and the project owner tried phases 10, 13, 14 and 17 in a
window. Nobody went through the whole checklist. **Open for Windows**, where it was built on one computer, its window
opened, and `scene` was drawn. But 15 tests failed there (`docs/WINDOWS.md`). They were changed since, and not
run there again. Nobody went through the checks.

The main idea holds: separately compiled modules, each with its own egui version, can share one window at
a small cost per frame, and one that fails does not take the others along. No change to rustbridge or egui
was needed.

Before building on it, in this order:

1. Go through the checklists in `docs/LINUX.md` and `docs/WINDOWS.md`, and run the tests on Windows again. This is
   the largest unknown.
2. Choose a font that covers Japanese, or whatever else is needed, and then test input methods by hand.
3. Keep unpacked libraries between runs. See "Startup".

## Success criteria

"Tests" are automatic tests that run real modules without a window. "By hand" means that the project owner
tried the phase on a Mac and reported that it works. The single steps were not recorded.

| # | Criterion | macOS (Apple Silicon) | How it was checked |
|---|---|---|---|
| 1 | No feature code in the shell | Passed | Menus and panels come from the manifests. Tests, by hand |
| 2 | Two egui versions side by side | Passed | `search` on 0.35, `notes` and the shell on 0.38. Tests, by hand |
| 3 | Text fields work | Passed, except input methods | Tests, by hand. Input methods only with simulated events |
| 4 | A module calls another's service | Passed | Tests, by hand. A cycle of calls is refused with `busy` |
| 5 | Code is loaded only when needed | Passed | Tests, by hand |
| 6 | A panic stays in its panel | Passed | Tests, by hand |
| 7 | Under 2 ms per frame at p99 | Passed | Measured, see below |
| 8 | All of this on three systems | **Not yet** | Linux: tests, and some phases by hand. Windows: the window opened, and some tests failed. See above |

## Measurements

Apple M1 with 16 GB, macOS 27.3, rustc 1.101, release build, on battery. `cargo xtask measure` repeats
them. They were run three times, and the frame times at p99 differed by at most 0.1 ms.

They were taken without a window, at 1024 x 700 points and 2 pixels per point. They end with the triangles
for the GPU, so drawing on the screen and the shell's tabs and menus are not included.

### Frame time

3000 frames each, with the pointer moving in every frame. Times are in ms, from the last run.

| Panel | Panel p50 | Panel p99 | Panel max | Whole frame p99 |
|---|---|---|---|---|
| `notes`, 20 notes | 0.08 | 0.15 | 0.16 | 0.16 |
| `notes`, 20 notes, typing | 0.11 | 0.23 | 0.25 | 0.23 |
| `search`, 10 notes of 500 characters | 0.03 | 0.08 | 0.11 | 0.09 |
| `search`, 100 notes of 500 characters | 0.18 | 0.25 | 0.29 | 0.26 |
| `search`, 1000 notes of 500 characters | 1.42 | 1.55 | 1.72 | 1.56 |

`search` gets all notes through the service in every frame, so its time grows with them: at about 1300 such
notes it would pass 2 ms. A module with more data should be told when it changes instead of asking in every
frame. The contract has no such message yet.

**Update, phase 6:** that message exists now, and `search` keeps the notes until they change. With 1000 notes,
its p99 went from 1.55 ms to 0.93 ms (one run, same machine). Drawing only the visible rows brought it to at
most 0.17 ms in four runs. The number and length of the notes hardly matter any more: with 5000 characters
each instead of 500, it is no slower. The tables are from before this.

### Startup and memory

Each module has one or more small panels, and all of them are shown at once. The modules are copies of one
library, `crashy`, on egui 0.38. Each number is the median of three processes, from the last run.

| Modules | Panels each | Find, ms | Load, ms | First frame, ms | Frame p99, ms | Memory, MB |
|---|---|---|---|---|---|---|
| 0 | 0 | 0.1 | 0.0 | 0.0 | 0.0 | 11.9 |
| 1 | 1 | 0.3 | 183.6 | 3.4 | 0.1 | 27.9 |
| 5 | 1 | 0.4 | 815.4 | 30.2 | 0.2 | 73.5 |
| 20 | 1 | 1.2 | 2955.4 | 89.8 | 0.6 | 232.3 |
| 1 | 5 | 0.3 | 182.9 | 12.4 | 0.2 | 45.7 |
| 1 | 20 | 0.3 | 185.4 | 47.9 | 0.4 | 112.0 |

- **Memory:** about 11 MB for each further module with one panel, and about 4.4 MB for each further panel of
  the same module. Every panel has its own egui state and font texture.
- **Startup:** finding modules costs almost nothing. Loading costs about 150 ms for each module, while the
  window stands still. It applies only to modules with a visible panel, but 20 of those take 3 seconds.

Most of the loading time comes from macOS, which takes about 120 ms to load a library file it has not seen
before. Loading the same file again, even in a new process, took about 2 ms. A copy with the same content
counts as new. The shell unpacks every library to a new temporary file at each start, so it always pays.
Unpacking and checking takes another 30 ms.

**Update, phase 6:** a panel now draws only if there is a reason, and the shell shows its last frame otherwise.
With 20 modules visible and the pointer over one of them, a frame takes 0.1 ms at p99 instead of 0.6 ms (two
runs, same machine). 20 panels of a single module did not get faster: input for one of them draws all.

Keeping the unpacked libraries in a private directory, named by checksum, should avoid most of this after
the first start. rustbridge's `extract_library_verified` can unpack to such a directory. The checksum of a
kept file has to be verified before each load, or whoever can write there could run code in the shell. This
was not built, and other systems were not measured.

## Linux

One computer, on 2026-12-30: Ubuntu 26.04.1, KDE on Wayland, AMD Radeon AI PRO R9700 with Mesa 26.2.4 (Vulkan 1.4),
rustc 1.101. The project owner tried a few things by hand on Wayland, listed below.

- The workspace and the modules build, and all tests pass. Modules on egui 0.35 and 0.38 load as `.so` files.
- `scene` draws with wgpu 31 in the shell on wgpu 30, through Vulkan. Tests check the pixels, also while the panel
  is resized in every frame. In the window it was seen in a screenshot on X11. On Wayland it ran without errors in the
  log.
- By hand, on Wayland: the shell's window was stretched across two monitors, both 1920 x 1200 at 100% scaling. The tab
  of `scene` was moved into a floating window and around in there, and kept showing its cubes.
- Vulkan's validation layers, with checks of synchronization, report nothing about canvases: in the tests with the
  graphics card and with `llvmpipe`, and in the window on X11 and Wayland. To see whether they would, the step that
  restores the layout was taken out for one run. They reported 20 errors, while all tests still passed.
- With `--renderer opengl`, `scene` says why it can't draw, and `notes` works beside it.
- Dialogs of modules, tried on Wayland and X11 with a throwaway module that needs nobody to click: a question and KDE's
  dialog to save a file were open at the same time. When the module of the second one panicked, that dialog vanished,
  and the other module went on. Closing the shell while the dialog was open ended without an error. No pause between two
  frames of a panel reached 20 ms while the dialog opened.
- `rfd` has no way to close a dialog that is open. `ashpd` closes it by ending the connection to the desktop, which took
  less than 0.4 ms in three tries.
- Tasks and notifications, tried once each on Wayland and X11 with a throwaway copy of the shell that clicks and types by
  itself: while `crashy` worked on a thread and showed its progress, text was typed into `notes`, and no two frames were
  more than 19 ms apart. After a click on Cancel, the task was gone within half a second, and `notes` still had the
  keyboard. When `crashy` panicked during a second task, that vanished. How the status bar, its menu and the
  notifications look was seen in screenshots on Wayland.
- Shortcuts, tried once each on Wayland and X11 with a throwaway copy of the shell that makes its own key events: they
  made a note, went to the search, opened a note in a tab and opened KDE's dialog to save it. What was typed afterwards
  went to the right panel each time. No person has pressed the real keys yet.
- Undo and Save, tried once each on Wayland and X11 in the same way: Ctrl+Z and `Edit/Undo` changed the note, and typing
  went on there. `File/Save` saved the tab in front, and the tab had the keyboard again afterwards.
- Menus and commands without the mouse, tried once each on Wayland and X11 in the same way: F10, the arrow keys and Enter
  undid a change, and Escape led from the search for commands back to the note. The search opened a note in a tab, where
  typing went on, and Ctrl+S saved it. How the search looks was seen in a screenshot on Wayland. How an item looks that
  was selected with the arrow keys was not.
- The tests with a GPU sometimes crashed on Linux: 25 of 204 runs, with six at the same time. In all four backtraces,
  Vulkan's loader (1.4.341) was unloading a driver for one instance while another thread used a second one. The tests
  now share one instance, as the shell and its modules do, and 336 runs passed.
- The test for the gate of phase 12 found that a note opened in a tab with Ctrl+O did not take what was typed, until its
  text field got a click or Tab. Now the module gives the field the focus.

- Bundles that were built before panels could be open several times work without a new build. This was tried once with
  all four, in a test without a window.

### Memory of closed copies

20 copies of a small panel were opened, drawn and closed, 50 times in a row. Release build, processor AMD Ryzen
Threadripper 1950X, module `crashy` on egui 0.38. The numbers are the resident memory of the process.

| Round | All open, MB | All closed, MB |
|---|---|---|
| before | | 16.5 |
| 1 | 61.8 | 19.7 |
| 2 | 61.9 | 19.8 |
| 10 | 61.9 | 19.8 |
| 50 | 61.9 | 19.9 |

So the memory of closed copies is given back, and nothing piles up. For this, the tool tells the C library to return
free memory to the system. By default, glibc keeps it for later: then it was 109 MB with 20 copies open and 92 MB with
none, and that did not grow either, in 100 rounds.

### Frame time on Linux

Ubuntu 26.04, AMD Ryzen Threadripper 1950X, rustc 1.101, release build, `cargo xtask measure`. The conditions are those
of the tables above. It was run twice, and the times at p99 differed by less than 0.1 ms. These are from the second run,
in ms.

| Panel | Panel p50 | Panel p99 | Panel max | Whole frame p99 |
|---|---|---|---|---|
| `notes`, 20 notes | 0.18 | 0.19 | 0.22 | 0.21 |
| `notes`, 20 notes, typing | 0.24 | 0.48 | 0.90 | 0.50 |
| `search`, 1000 notes of 5000 characters | 0.13 | 0.14 | 0.18 | 0.15 |
| `trend`, 8 lines, an hour | 2.62 | 2.77 | 4.66 | 2.88 |
| `trend`, 8 lines, an hour, while it is moved | 2.79 | 3.09 | 3.73 | 3.21 |
| `trend`, 8 lines, 30 days | 2.43 | 2.60 | 4.16 | 2.68 |
| `trend`, 8 lines, 30 days, while it is moved | 2.11 | 2.39 | 3.80 | 2.46 |
| `table`, 8 columns, an hour | 1.36 | 1.56 | 2.97 | 1.64 |
| `table`, 8 columns, 30 days | 1.90 | 2.11 | 4.02 | 2.22 |

- A chart with 8 lines that fills the window stays well below the 8 ms of the gate of phase 13. It misses the goal of
  2 ms for a typical panel. It draws only when something changes, such as the pointer over it.
- `source` calculates and reduces 8 tags on its own thread. That took 3 ms for an hour, 25 ms for a day, 150 ms for
  30 days and 195 ms for 900 days (one run, 2000 points for each tag). The chart shows the old values until then.

A module loads in 28 ms here, instead of about 150 ms on macOS. 20 modules with a panel each load in 0.56 s and take
203 MB in all, with 0.2 ms for a frame at p99.

## The historian

Phase 13 is the first use that was not made to test the shell. `source`, `tags`, `trend` and `table` were built without
any change to the shell, the SDK or the contract. They know each other's services and data types, but not each other.

- What the four modules share is a crate with their data types, `libs/historian-data`. Two modules could write these
  types twice, as `notes` and `search` do. With four, mistakes in the encoding would be likely.
- `egui_plot`, `egui_table` and `egui_ltreeview` work in modules as they are. The shell does not know them.
- Popups can't reach beyond a panel, and in a chart that did not matter. egui moves them inward, and the hints of a chart
  fit into a panel of 240 x 170 points.
- A module is not told about its own selection. `trend` has to remember which chart it has selected.
- Libraries of these modules are around 200 MB with debug information, and the tests copy them often. Without it, the
  tests of the historian take 16 s instead of 65 s.
- LibreOffice 26.2 takes a time in a CSV file as a date only without the offset of the time zone. So that is in a column
  of its own.

Everything was tried in tests on Linux. The project owner also tried it in a window there, on Wayland, and reported that
it looks good. The single steps were not recorded.

### Values from a database

Measured on the Linux computer above on 2026-12-30, with `cargo xtask measure <database>`. Postgres 18.7 ran on the same
computer with the settings of Ubuntu, and its database was filled as `docs/POSTGRES.md` says: 25.9 million values, a
value each second for 10 tags and 30 days. The table shows the time from a click on a time range until a chart of 8 tags
stands still with its new values, in ms, with 60 frames a second.

| Time range | First | Median of the others | Max of the others |
|---|---|---|---|
| an hour | 57 | 57 | 58 |
| 8 hours | 106 | 140 | 140 |
| a day | 40 | 40 | 40 |
| a week | 91 | 91 | 91 |
| 30 days | 91 | 91 | 91 |

- The goal was under a second. Two things were needed for that. Values of all 8 tags are read with one query, since one
  for each tag took 3.7 s for 30 days instead of 1.3 s. And a table has the lowest and highest value of each minute,
  which brought it to 0.09 s. Triggers keep that table up to date.
- 8 hours take the longest, since the parts of the chart are shorter than a minute there. So all 230,000 values are
  read.
- The database was filled shortly before, so its values were in memory. Longer time ranges than 30 days, values that
  have to be read from the disk, and a server on another computer were not measured.

A server was stopped, frozen and started again while a chart asked for other values twice a second. The longest frame
took 24 to 40 ms, and 31 ms while the server was running, in a build without optimization. The chart kept its line, and
the status line said why there were no new values. The chart had new ones 1.8 s after the server was back.

### Current values and alarms from bulkhead

Phase 17 was tried with one real node (commit cecab07) and its example `scada` on the Linux computer above: with the
module `source` in the harness, and with `source`, `tags`, `trend` and `alarms` as libraries in the shell, without a
window. Pictures of the panels were looked at.

- The node can hold a request until something changes. So a new value comes in at once, without asking all the time.
- A register that counts up ten times in a second came in five times in a second, as intended.
- When the device or the node was stopped, the gap began within 0.2 s of the last value. When the node was back, the
  line went on after the gap.
- A value of 200 raised an alarm, and a click on "Acknowledge" acknowledged it in the node.
- Neither the shell, the SDK nor the contract had to change. The harness got a way to move the pointer out of a panel.
- A picture showed what no test had looked for. After a click on "Acknowledge", the list was sorted again, and the
  button of the next alarm was under the pointer. A double click would have acknowledged that one too. Nothing moves
  there now while the pointer is in the panel.
- With 10,000 alarms, a movement of the pointer in the harness took 1.9 ms at p99 in a release build, for three frames.

Later, the app `recorder` of bulkhead (branch `feature/scada-recorder`) wrote the values to Postgres 18.7, and `source`
read both the database and the node:

- A chart of 40 seconds and one of 15 minutes showed the stored values and the current ones as one line. While the node
  was killed, both had a gap.
- A value written to the device was in Postgres as a step, and raised its alarm.
- Postgres was stopped for six seconds without a warning. All values of that time were there afterwards.
- A picture showed a mistake in `trend`. If a value was the same for long and then changed at once, all of the time
  before was filled with colour. The crate for plots draws points that are closer than a pixel as an area, and connects
  areas with areas. Turning that off made a chart with 8 lines take 9.8 ms at p99 instead of 2.9 ms. Now only points
  that are close to each other are drawn that way, which took 2.8 ms.

Not tried: more than one node or device, a node on another computer, and a node that answers slowly.

### A cluster of bulkhead

Phase 18 was tried with three real nodes on the Linux computer above: with the module `cluster` in the harness, and with
`cluster` and `topology` as release bundles in the shell, without a window. Pictures of the view were looked at. The
nodes had a timeout of 1 s and a lease of 2 s.

| What | Measured |
|---|---|
| From "Connect" to three nodes with a connection | 18 ms |
| From killing the primary to the lost connection in the status line | 4 ms |
| To the notification that the node is gone, which the other nodes have to say | 0.9 s |
| To the notification of the new primary | 3.2 s, and 12 ms after the event of that node |
| From starting the node again to a connection | 3.6 s, since the attempts get rarer |
| From the confirmed switchover to the notification of the new primary | 0.24 s |
| Requests to draw while nothing changed, in 5 s | 0 |
| A frame of the shell with the view | 0.46 ms at p99, for 3,223 frames |

These are single runs, not series. With a wrong key for one node, the other two were connected as fast as before.

- The pictures showed mistakes that no test had looked for. The text below the boxes went through one of them, and a
  time was cut off.
- A real node showed one more. When a standby has become the primary, its apps start a moment later, and bulkhead has no
  event for that. The view said "standby" for an app that was running. Now the module also asks every two seconds.
- bulkhead repeats some events, such as one for each connection that is down. The module leaves out repetitions of a
  state, but not of something that happened, such as a crash.
- Neither the ABI nor `HostApi` had to change. The manifest got `start`, and the shell has no word of bulkhead in its
  code.

Not tried: a window, nodes on other computers, a slow network, clocks that differ, and more than one pair.

### The size of the window
The shell was started several times in a row with the same saved state, and its window was resized, maximized and closed
in between. The windows were real, but nobody could see them: KWin 6.6.7 ran with `--virtual`, which needs no screen,
with one or two monitors of 1920 × 1080. Its scripts moved the window and told its size. X11 was the Xwayland of the
same KWin. This was on Linux only. Nobody has tried it at a desk yet, and no other desktop was tried.

| Case | Wayland | X11 |
|---|---|---|
| Before: window of 2400 × 972, started again | 1024 × 700, and a floating panel moved from (1500, 600) to (524, 400) | not tried |
| 3800 × 1000 across two monitors, started again twice | the same size, and the floating panel at (3200, 600) stays | the same |
| Maximized, started again | maximized, and a floating panel outside of the normal size stays | the same |
| No longer maximized after that | the size from before | the same |
| 3800 × 1000, but one of the two monitors is gone | 1728 × 972 | 1920 × 972, as KWin wants it |
| The same with a monitor at 150 % | 1728 × 972 | not tried |
| Four starts with the interface at 130 %, also at 150 % scale | the size stays the same | not tried |

- **On Wayland, a smaller size that is asked for in the first frame is lost.** KWin answers that frame with the size
  that the window had then. So the shell asks again until the window fits, for a second at most.
- **On X11, a window can't be maximized before it is shown.** The shell asks for it with the first frame. Until then,
  the window is small, and egui moves floating panels. So they are put back whenever the size changes within the first
  second, unless the user has done something.
- **winit knows little about monitors on Wayland.** It has each of them twice, rounds a scale of 150 % up to 2, and does
  not say whether one is rotated. So the shell saves which monitors there were, and touches the size only if they are
  others now.
- Asking for the monitors takes 5 µs in each frame, and 18 µs at most in 230 frames.

### Minimized panels
Tried in the same way, on Linux with Xwayland only, with real clicks (XTEST) on the triangles and the strip. A floating
panel and a docked one were minimized, the program was started again, and both were brought back, in both orders. Before
and after, the pictures of the window were the same, except for the color of the title that has the focus. Nobody has
tried it at a desk yet.

- **`egui_dock` 0.23 has no strip, but enough to build one.** The triangle sets `collapsed` on the tabs, which can be
  read. Its own way to minimize a floating window can't be read or saved, so the shell turns that off.
- **Places have to be remembered as if nothing was minimized.** If two neighbours are minimized one after the other, the
  second one is alone by then, and would not know of the first. So the shell first puts the minimized ones back in its
  description, and looks for the neighbours there. A test with random divisions, and random orders of minimizing and
  bringing back, always ends with the arrangement from before.

### Saved layouts
Tried in the same way, on Linux. On Wayland, the clicks came through `libei`. There were two monitors of 1920 × 1080,
and three layouts: 3600 × 900 across both, 900 × 600, and maximized.

| Case | Wayland | X11 |
|---|---|---|
| The program starts with each of the three | the right size, and the floating panel in its place | not tried |
| Switched five times while it runs, also from maximized to a smaller size and back | the same | the same, but the wide one only gets 1920 × 900 |

On X11, KWin makes a window fit on one monitor if it asks for a larger size. Nobody has tried any of this at a desk yet.

### Menus for what is selected
Tried in the same way, on Linux, on Wayland and on X11, with the same results. The tags were in a floating panel of 230
× 200 points, above the notes.

- A right click on a tag selected it and showed "New chart", beyond the edge of the panel. A click on that opened the
  chart. A right click on a folder, then Down and Enter, opened a chart with its three tags.
- A right click on a note showed its three commands. One on a chart showed "Duplicate chart" of `trend` and "Save values
  as CSV" of `table`, with a line between them.
- Shift+F10 and the Menu key opened the menu in the corner of the panel, and Escape closed it.
- The bundles of `notes` and `search` from before, which know nothing of this, worked as they did, without a menu.

Nobody has tried it at a desk yet.

- **The menu needed no new function in the contract**, only a list in the manifest and a service of the shell.
- **Modules on any egui version get the same menu**, since the shell draws it.
- **A tree from another crate fits in.** `egui_ltreeview` only says which node was clicked with the right button when it
  shows a menu of its own. `tags` closes that one in the same frame, so that it can't be seen.
- **A menu that closes can still have the focus.** egui leaves it at the item for one more frame. At first, the shell
  took that for a click elsewhere, and did not give the keyboard back to the panel. A test found it.

### Properties and alarms
Tried in the same way, on Linux and on Wayland only, with a node of bulkhead, its recorder and a Postgres server that
were started for the trial. `PLAN.md` has the results of the gate, under phase 20.

- **A page with properties needed nothing new in the contract** but a list in the manifest. Like a page of the options,
  it is a panel with an ID from another list, and the module knows the selection already.
- **Saving when a field is left is harder than a button.** A click on another tag takes the keyboard from the field when
  the button goes down, and selects the tag when it goes up. In between, the text was sent, and the database had already
  refused it. So the reason was on a page that nobody saw. The tests had only the two cases in which one comes clearly
  before the other. A trial with a real pointer showed the third.
- **Two modules had pages at once**, `source` for tags and `trend` for charts. No kind has pages of two modules yet,
  apart from tests, so the choice between them is not used by anybody.
- **A table that follows the time moves under the reader.** Each step drops rows at the top. The rows that can be seen
  stay in place now, unless the last one is among them. egui scrolls one frame later, so the module has egui draw that
  frame twice, and nobody sees the jump.
- **A second item beside the selected one** can add something to a kind without a new version of it. Modules from before
  ignore it.

## Web pages

Links were part of `FrameOut` from the start, but no module used them, and nothing tested the whole path. `crashy` has two
now: one opens in the browser, and one to a file is refused.

**A prototype with `wry` was dropped.** It is on the branch `web-window`, which is not meant to be merged. A separate
program showed a page with the web view of the system, in a window of its own. It worked on Linux, on Wayland and X11,
and the project owner tried it at a desk. But `wry` can't put a page into a panel on Wayland, and a window beside the
shell is not worth a second program, WebKitGTK and a licence exception. It took about a second to open a page, and 103 to
212 MB.

Two engines draw into a picture, which a module could show in a panel. None of this was built:

- **Servo 0.9** is written in Rust. Others have shown its pictures in iced. It brings in 775 crates, and `cargo deny`
  refuses 86 of them, 85 for MPL-2.0.
- **Chromium**, with the crate `cef`. The smallest download is 106 MB on macOS, 132 MB on Windows and 246 MB on Linux. Its
  licences were not checked.

With both, a module would have to pass on the pointer, the keyboard and input methods, and the engine would need updates
for security.

- **The crate `webbrowser` does not use `xdg-open` first.** It asks `xdg-settings` for the default browser, and starts that
  itself. Trials should set `BROWSER` to a stand-in, or they open tabs in the real one.

### Markdown in panels

Documentation is the usual reason for a web page, and it needs no browser. The SDK draws it with `egui_commonmark`.
Frame times in a release build on the Linux computer (Ryzen Threadripper 1950X), over 1,000 frames in which the pointer
moves, for a panel of 600 by 800 points:

| Text | egui 0.38, median / p99 | egui 0.35, median / p99 |
|---|---|---|
| The help for charts, 1.4 KB | 0.20 / 0.21 ms | 0.18 / 0.19 ms |
| This file, 32 KB | 2.13 / 2.62 ms | 1.91 / 2.37 ms |

- **All of a text is read and laid out in each frame**, also what can't be seen. So one as long as this file is over the
  target of 2 ms. It is only drawn while something happens in its panel. Long texts should be split into pages.
- **Tables are for wide panels.** Their cells don't wrap. In the help for charts, at the right of the window, a table with
  two columns had most of the second one cut off. It is a list now.

## Tests of modules

Phase 16 added a harness with which a module tests its panels in its own directory. Measured on the Linux computer
above, in builds without optimization, as the median of five runs:

| Module | Tests of panels | Time |
|---|---|---|
| `notes` | 9 | 0.14 s |
| `search` | 8 | 0.13 s |
| `tags` | 7 | 0.15 s |
| `trend` | 13 | 0.25 s |
| `table` | 9 | 0.10 s |
| `source` | 5 | 0.34 s |
| `scene`, without a GPU | 1 | 0.07 s |

One more test of `source` starts a Postgres server, and all six take 1.4 s. For comparison, the 17 tests of the
historian with built libraries in the shell take 18 to 20 s. Building is not included in any of these times.

- **Mistakes on purpose.** 25 were put into the modules, one at a time. The tests noticed 20, among them two threads
  that no longer had the panel drawn again, and two services missing in manifests. The other five each took away a call
  of `request_repaint` that turned out to change nothing: egui draws again by itself after input and when a table is
  new. So the user would not have seen these either.
- **Wrong rules on purpose.** Three were put into the harness, and two into the shell. At first, nothing noticed when
  the harness did not draw the other panels of a module after input. Both run a step for that now. In the shell, an
  older test finds that mistake, and the common steps don't.
- The tests found no mistake in a module. They were written after the modules, which the tests in the shell had covered.
- Text is a good handle for widgets, but a plot has none. Some tests of `trend` point at places in it, which they
  calculate from the size of the panel.

## Services with types

Since 2027-01-01, the SDK turns the requests and answers of services into bytes, and modules see only types. The bytes
stayed the same. Checked on Linux, on the computer above:

- **Old and new modules together.** The tests of the shell and of several modules were run with `source` and `notes` from
  before and the other modules new, and the other way round with `tags`, `trend`, `table` and `search` from before. All
  926 passed. `alarms`, `cluster` and `topology` are in none of these tests. For them, only the tests that pin their
  bytes say so.
- **Frames take as long as before.** `cargo xtask measure` was run twice with the modules from before and twice with the
  new ones, in turn. The medians differ by at most 0.07 ms, and by 0.06 ms between two runs of the same modules. At
  p99, the differences are 0.16 ms and 0.22 ms. With 8 lines over an hour, the chart needs 2.9 ms at p99 on this
  computer, both before and after.
- A module that only refuses requests, as `crashy` did, has to name their methods now. The SDK refuses the others.

## One change of the module contract

### The corners of triangles as plain bytes
With `abi` 1, a mesh had the numbers of its vertices as `postcard` writes them, in one to five bytes each. With `abi` 2,
each has four. That makes the message of a chart a little larger, and takes much less time. Measured on 2027-01-01 with
`cargo xtask measure` on the computer above, three runs each of the release builds before and after, in turn. The
numbers are the time for one frame of the panel in ms, from the lowest to the highest run:

| Panel | Median before | Median after | p99 before | p99 after |
|---|---|---|---|---|
| `notes` with 20 notes, typing | 0.24 to 0.25 | 0.19 | 0.48 to 0.49 | 0.41 to 0.42 |
| `search`, 1000 notes of 500 characters | 0.13 | 0.12 | 0.14 | 0.13 to 0.14 |
| Chart with 8 lines over an hour | 2.70 to 2.71 | 1.82 to 1.85 | 2.90 to 3.05 | 2.06 to 2.18 |
| The same, while it is moved | 2.84 to 2.87 | 1.81 to 1.92 | 3.31 to 3.63 | 2.22 to 2.28 |
| Chart with 8 lines over 30 days | 2.46 to 2.48 | 1.65 to 1.69 | 2.73 to 2.82 | 1.94 to 1.97 |
| Table with 8 columns over an hour | 1.36 to 1.37 | 1.32 to 1.33 | 1.56 to 1.75 | 1.56 to 1.65 |

A line in a chart has soft edges, and needs 18 corners for each of its points. So charts gain the most, and come close
to the target of 2 ms. The runs after the change also had the events encoded one by one, and no panel got slower.

Two more runs of each, with everything that belongs to `abi` 2, gave 1.81 to 1.85 ms at the median for the first of these
charts, and 2.17 to 2.30 ms at p99. Before, it was 2.69 to 2.75 and 3.00 to 3.11. No panel was slower at the median.

### Old bundles
A directory with `notes` and `alarms` from before the change, and the other modules from after it: the shell started,
the chart worked, and "Problems" had three entries. Two said "it was built for version 1 of the module contract, and this
shell has version 2. It has to be built again". The third was `search`, which needs a service of `notes`.

### Touch
Tried with a program that sends touches to a KWin session without a screen, on Wayland. So winit and egui were the real
ones, and only the screen was missing:

- Two fingers moved apart to twice the distance: a chart went from 8 to 4 hours. Together again: 8 hours, and 0.02 hours
  (about a minute) beside where it was.
- One finger moved the chart, by 1.69 hours for 200 points.
- A finger that stayed for 1.3 seconds had opened the menu for what is selected. The menu stayed when the finger was
  lifted.
- egui takes the first finger for the pointer, and needs to know from the frame before where it is. So tests have to
  leave a frame between the first finger and the movement of both.

## Settings pages

- The messages for panels were enough. A settings page is a panel with an ID from another list of the manifest, so the
  contract got no new message or function, and modules on egui 0.35 and 0.38 can both have pages.
- A module asks for its page with the function that shows its panels.
- A panel that failed showed its error below its own place for one frame. In a tab nobody could see that, but the window
  with options grew by it. The error has the place of the panel now.
- winit 0.30 does not say on Linux whether the desktop is light or dark. The XDG desktop portal does. KDE Plasma 6.6
  answered "dark" on the computer above. With a small program in place of the portal, the shell followed a change to
  light while it was running. A change in the settings of a real desktop was not tried.
- eframe fills the window with almost black before each frame, with any colors. In a light shell, that showed at the
  rounded corners of tabs. Pictures without a window did not show it. The shell uses the color of panels now.
- Six runs with random clicks and keys, 2306 steps in all with seven modules, led to no panic, and the shell went idle
  afterwards each time.

Tried in tests, in pictures drawn without a window, and by starting the program in a KWin session without a screen, all
on Linux. The project owner also tried it in a window there, on Wayland, and reported that it looks good. The single
steps were not recorded.

## What every program has

Found while phase 21 was built, on the Linux computer, in a release build where times are given:

- **Nested Markdown can end the program.** A list in a list in a list takes more time and memory with each level: the
  first frame took 20 ms with 200 levels, 0.4 s with 1,000 and 3.1 s with 3,000. A line of 40 KB with 20,000 levels used
  up the memory, and the system ended the program. So no more than 32 are drawn. Other odd texts did no harm.
- **A long text costs time in every frame**, since all of it is laid out, also what can't be seen: 245 ms for 280 KB of
  short lines. In one long paragraph, 250 KB take 2 ms after the first frame. So the shell takes at most 100,000 bytes from a module.
- **egui loses keys while it scrolls.** A new movement starts from where the animation is, and not from where it leads. Of
  three quick presses of Page down, one counted. The shell scrolls without an animation there.
- **What happens out of view did not happen**, for the user. In the list of modules, the question about modules that need
  another one came up below the visible part. Only a picture showed that, and no test did. The page scrolls there now.

## A text editor

### A large file
Measured on 2027-01-01 on the Linux computer above, with the release build of `editor` and a file of 100,000 lines. Time
for one frame of the panel in ms, 3000 frames each. Where three runs differ,
the lowest and the highest are given:

| The user | Median | p99 | Longest |
|---|---|---|---|
| moves the pointer | 0.20 | 0.21 | 0.24 to 0.29 |
| scrolls with the wheel | 0.26 | 0.27 | 0.80 to 0.84 |
| types a letter every fourth frame | 0.13 | 0.25 to 0.26 | 0.85 to 0.92 |
| changes the first line, then goes to the end, every 20 frames | 0.65 to 0.71 | 1.70 to 1.71 | 1.74 to 2.20 |

Opening the file takes 12 ms until the module has the text. `cargo xtask measure` repeats this.

**What the colours cost.** Without them, the first three took 0.16, 0.21 and 0.10 ms at the median. For the colours of a
line, all lines before it have to be read, since a comment can begin in any of them. The editor remembers what goes on from
each line to the next, and reads again only from the first changed line on. The last row is the worst case. When all was
read in up to 20,000 lines per frame, it took 7.7 ms at p99. Now a frame reads 96 KiB at most, and the colours follow in
the next frames.

### Tried without a screen
On 2027-01-01, the release build was tried in sessions of KWin without a screen on the Linux computer (Wayland), with keys
and clicks sent by a script. Files of this repository were opened with `File/Open recent`, edited and saved. Searching,
several tabs, the question before closing, and the files after a restart worked. The keys of Vim were turned on in the
options, once in light and once in dark. Then `3dd`, `v`, Ctrl+F, `/`, `ciw`, `n`, `.`, `:w`, `u` and `:q` did what they
should, and the saved file differed only in what was changed.

**Not tried:** macOS, Windows, X11, a person at a desk, a real dialog of the desktop for `File/Open…` and `File/Save as…`,
a touchpad, and an input method.

The pictures showed two faults that no test did:

- **The numbers of the lines were not beside their lines.** egui scrolls after it has painted, and the numbers took the new
  place already. While the wheel turned, they were ahead by one frame, and after a jump to the end they could stay 3 pixels
  too low.
- **Comments looked like all other text**, since the usual colour of egui is a grey itself. The editor has a stronger one
  now.

## Input methods and several monitors

- Simulated input method events work: unfinished text, committed text and the place of the candidate
  window. **No real input method was tried.**
- Japanese text shows as boxes, since Roboto has no such characters. A test by hand needs another font
  first. Its licence can be OFL-1.1 (question 3 in `PLAN.md`).
- A change of scaling while a panel is in use works in a test: the text is drawn at the new resolution, and
  the text field keeps its content and focus. **Moving a real window between monitors was not tried.**

## Accessibility

Today a screen reader finds nothing inside module panels. An experiment outside this repository, without a
screen reader, asked whether that can be changed. It can:

- A module on egui 0.35 (AccessKit 0.24) produced its tree, and the shell's AccessKit 0.25 could read it as
  JSON. That these two versions agree is luck, not a promise. The contract would need its own node type, as
  it has for meshes.
- eframe passes on one tree update per frame. A module's nodes can be added to it in `Plugin::output_hook`,
  part of egui's public API. Two copies of a panel ended up in one valid tree, with their widgets in the
  right places.
- The IDs must be changed for each panel, since two panels can use the same ones.
- A click sent through AccessKit reached the button in the module.

Not tried: a real screen reader, and moving the focus.

**It need not break the contract.** At first, the plan was to add fields to `FrameIn` and `FrameOut`, which would be a
breaking change. New messages can do the same, and older modules refuse those without harm, as with drag and drop. This
comes from reading the code, and was not built.

**What it costs in a frame.** It costs something only while a screen reader runs. Time for one frame on the Linux
computer, with a copy of the SDK in which egui always describes its widgets. Two runs of 3000 frames, and one for the
chart. What the shell would do with the descriptions is not included.

| Panel | Without, median / p99 | With, median / p99 | Widgets |
|---|---|---|---|
| `notes`, 20 notes | 0.18 / 0.20 ms | 0.22 / 0.23 ms | 61 |
| `search`, 1000 notes | 0.13 / 0.15 ms | 0.16 / 0.19 ms | 91 |
| `trend`, 8 lines, an hour | 2.76 / 3.04 ms | 2.83 / 3.50 ms | not counted |
| `table`, 8 columns, 30 days | 1.88 / 2.25 ms | 2.76 / 3.42 ms | 1,591 |

## What else was learned

- Panels can't be handed the focus in the frame of a click, since egui takes it away again. Menu actions run
  after the panels are drawn.
- egui_dock can't restore its own saved state reliably, so the shell has its own format for the layout.
- An error returned by a module leaves it usable. After a panic, rustbridge refuses all further calls, so the
  module's unsaved data is lost.
- A module that hangs freezes the shell. Running modules in the same process can't prevent that.

The optional tray icon was not built. All known limitations are in `docs/GAPS.md`.
