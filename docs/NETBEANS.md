# What the NetBeans Platform offers, and what panework could take from it

Research from 2026-12-30, as a basis for choosing what to build next. What was chosen from it is in `PLAN.md`, from
phase 10 on. Everything that had the verdict "Do" is built by now, so the tables were brought up to date on 2027-01-01,
after phase 20.

## How this was made

- The source of the platform was read: `apache/netbeans`, commit `ed37ff20`, directory `platform/`, 116 modules.
- Eight applications built on it were searched for what they use: Gephi (graphs), SNAP (satellite images), VisualVM
  (Java monitoring), Constellation (graph analysis), Autopsy (forensics), OpenSim (biomechanics), the jMonkeyEngine SDK
  (games) and PraxisLIVE (visual programming).
- **Apps** below says how many of the eight have at least one source file that uses the feature. It comes from
  searching for imports and names, without tests. It shows what is common, not how well it works or how much users
  need it.
- None of these programs was started.

| Verdict | Meaning |
|---|---|
| **Have** | panework does this. A number is the phase that brought it, if it was chosen from this list |
| **Later** | Useful, but costs more or can wait |
| **Module** | Possible today inside a module, with an existing crate. The shell needs no change |
| **Low** | Possible, with low priority. `PLAN.md` lists what each would take, in section 9 |
| **No** | Too hard for what it brings, or it makes no sense here |

## Windows and layout

| Capability | Apps | panework today | Verdict |
|---|---|---|---|
| Docked, tabbed windows that the user can rearrange | 8 | Yes, with `egui_dock` | **Have** |
| Layout is saved and restored | 8 | Yes | **Have** |
| Several windows of one kind, opened while running, each with its own title | common | Yes, if the manifest says so | **Have**, 10 |
| "Modified" mark, and asking before a window or the program closes | 7 | Yes | **Have**, 10 |
| Reset the layout | built in | Yes. Copies of panels stay open | **Have**, 14 |
| Maximize a tab | built in | No, and not in `egui_dock` | **Later** |
| Undock into a window of the operating system | 2, by code | Floating inside the shell's window | **Later**, phase 9 |
| Slide a window to the edge of the screen (auto-hide) | built in | A strip for minimized panels | **Have**, 19 |
| Window groups | 0 | Layouts with names | **Have**, 19 |
| Roles (one layout for each task) | 1 | Layouts with names | **Have**, 19 |
| Several views of one document in one tab (MultiView) | 2 | A module can draw its own tabs | **Module** |

## Commands, menus and keys

| Capability | Apps | panework today | Verdict |
|---|---|---|---|
| Menu bar put together from modules | 8 | Yes, from the manifests | **Have** |
| Commands that are enabled by the selection | 7 | Yes, `needs` in the manifest | **Have** |
| Keyboard shortcuts declared by modules | 8 | Yes, in the manifest | **Have**, 12 |
| Shortcuts that the user can change, with profiles | built in | No | **Later** |
| Standard commands (Save, Undo, Find) that go to the active window | 6 for undo | Yes | **Have**, 12 |
| Search for a command by name | built in; 2 add to it | Yes | **Have**, 12 |
| Toolbar | 7 | No. Needs icons in bundles | **Later** |
| Menu items with a check mark | common | No | **Later**, small |
| Context menus put together from modules | common | Yes, for the kind of item that is selected | **Have**, 19 |

## Talking to the user

| Capability | Apps | panework today | Verdict |
|---|---|---|---|
| File open and save dialogs | 8 | Yes, those of the system, with the crates `rfd` and, on Linux, `ashpd` | **Have**, 11 |
| Messages and questions | 8 | Yes, with text and buttons | **Have**, 11 |
| Progress of long tasks, with a cancel button | 8 | Yes | **Have**, 11 |
| Status line | 6 | Yes | **Have**, 11 |
| Notifications | 6 | Yes, without a list of old ones | **Have**, 11 |
| Wizards (dialogs with several steps) | 5 | A module can draw one in a panel | **Module** |
| Output window for text | 5 | Logs go to the terminal | **Later** |
| Help | 8 | A module can show Markdown in a panel, and put it into the menu "Help" | **Module**. A search in the help of all modules: **Later** |
| Reports about crashes | built in | Error page and Problems menu | **Have**. A report as a file: **Low** |

## Settings and appearance

| Capability | Apps | panework today | Verdict |
|---|---|---|---|
| Stored settings | 8 | Yes, each module saves its own state | **Have** |
| Options window with pages from modules | 7 | Yes, see below | **Have**, 14 |
| Themes, light and dark | built in | Light, dark or as the system, and the size | **Have**, 14. Own colours: **Later** |
| Branding: name, icon, About window | built in | Yes, from a file | **Have**, 14 |
| Splash screen | built in | No | **Low**. It makes sense only if starting is slow |
| Localization | 8 | No. Titles in the manifest are fixed | **Later**. Text outside Latin, Greek and Cyrillic needs a font first (question 3) |
| Passwords in the system's keychain | 1 | `source` does it, with the crate `keyring` | **Module** |

## Data

| Capability | Apps | panework today | Verdict |
|---|---|---|---|
| Services between modules (Lookup) | 8 | Yes, with versions | **Have** |
| Shared selection | 7 | Yes, one for the whole shell | **Have** |
| Drag and drop between modules | not counted | Yes | **Have** |
| Work in the background | 7 | A module can use threads and call `request_repaint`. `source` and `cluster` do | **Module** |
| Trees and tables (Nodes and Explorer, over 70,000 lines) | 8 | `tags` has a tree with `egui_ltreeview`, and `table` uses `egui_table` | **Module** |
| Properties window that shows whatever is selected | 7 | Yes, with pages from several modules | **Have**, 20 |
| Opening files by type (`File/Open` finds the module) | 5 | No | **Later** |
| Undo and redo | 6 | Only inside a text field | **Module**. The shell only routes the command, see above |
| Virtual file system | 8 | Modules read files themselves | **No**. Large, and nothing here needs it |
| Diagrams with nodes and lines (Visual Library) | 2 | `topology` draws a simple one by itself. `egui-snarl` is similar, and supports egui 0.38 | **Module** |
| Palette with items to drag | 2 | Drag and drop covers it | **Module** |
| Printing | 1 | No | **Low**, see below. A PDF first |
| **Charts** | 6 | **Not part of the platform.** Applications bring JFreeChart, JavaFX or their own. Here, `trend` uses `egui_plot` | **Module**, see below |
| 3D | at least 4 | Yes, on macOS, Linux and Windows | **Have**, and more than the platform offers |

## Running modules

| Capability | Apps | panework today | Verdict |
|---|---|---|---|
| Modules with versions and dependencies | 8 | Yes | **Have** |
| Signed modules | built in | Yes | **Have** |
| Start and stop hooks | 8 | Yes. Modules hear that the shell closes, and can ask to be loaded at the start | **Have**, 10 and 18 |
| Command line options and files to open | 4 | Only the shell's own | **Later** |
| Update centre | 6 | No | From a folder: planned, see "Order of work" in `PLAN.md`. From a server: **Low** |
| Turning modules on and off | built in, while running | No | **Low**: a list of modules, which counts from the next start. While running: **No** |
| Scripting | not counted | No | **Low**, as a module |
| OSGi, HTML user interfaces | not counted | No | **No**. OSGi is for Java. Web pages need a window of the system |
| Accessibility | through Swing | No. Screen readers see nothing in panels | **Low** |

## Beside other platforms

An overview that the project owner brought in on 2027-01-01, with the IntelliJ Platform and panework added. Unlike the
tables above, it does not come from reading code.

| | NetBeans Platform | Eclipse RCP (e4) | IntelliJ Platform | panework |
|---|---|---|---|---|
| Widgets | Swing, which draws by itself | SWT and JFace, with the widgets of the system | Swing, with many components of its own and guidelines for them | egui, which draws by itself. Each module brings its version |
| Modules | Module system with Lookup. OSGi is possible | OSGi (Equinox), with declarative services | Plugins with extension points | Native libraries with a manifest, and services with versions |
| Data and UI | Nodes and Explorer, with trees, lists and property sheets | JFace Data Binding, and EMF | A language of its own for forms | Selection and pages with properties. No common trees, tables and forms |
| Windows | Docked tabs and saved layouts | A model with perspectives and parts | Tool windows around an editor | Docked tabs, layouts with names, and a strip |
| Visual builder | Matisse | WindowBuilder | For Swing | None |
| Licence | Apache-2.0 | EPL-2.0 | Apache-2.0 for the open part | MIT or Apache-2.0 |

- **Drawing by itself is no problem, if everything follows the same rules.** IntelliJ shows that, with guidelines for
  each component. `CONVENTIONS.md` is the beginning of that here.
- **Binding data to widgets matters less here.** egui draws from the data in each frame, so there are no two copies to
  keep the same. What is missing are common widgets for trees, tables and forms.
- **Widgets of the system**, as in Eclipse, can't work here: a module hands over meshes.

## What can't work like in NetBeans

- **Modules can't share widgets or objects.** In NetBeans, one module can hand another a Swing component or a Java
  object. Here, only bytes cross the boundary. So everything shared needs a small format of its own.
- **Dialogs can't block.** NetBeans can wait for an answer in the middle of a method. Here that would freeze the shell,
  because everything runs on one thread. The answer has to come later, as a message.
- **What a module draws ends at the edge of its panel.** Menus and dialogs that need more room must be drawn by the
  shell.
- **Modules can't be unloaded.**

## Settings pages

**In NetBeans**, a module registers a page (`OptionsPanelController`) with a title, an icon, a position and words to
search for. The page appears in the Options window, at the top level or as a tab within another page. The window has
OK, Apply and Cancel. So each page has to say whether it was changed and is valid, and has to apply or cancel its
changes.

**In panework**, a module lists its pages in the manifest, and draws them like panels. Phase 14 built that. It needed
little that was new: the messages for panels existed, and each module already saved its own state. Two things differ:

- Changes count at once, without OK and Cancel. That saves several messages, and is common in newer programs. A page
  that needs a confirmation has its own button.
- The module of a page is loaded only when the page is opened.

Simple settings could also be listed in the manifest, for the shell to draw and store. That would need no code in the
module, but covers only simple cases, so it can come later.

## Printing

**In NetBeans**, the platform has a module for it, of about 5,800 lines, with a preview and page settings. A window
that wants to be printed supplies its pages (`PrintProvider`), and draws each one with Java's graphics. Of the eight
applications, one uses printing in its own code. A second has it only inside a copy of JFreeChart.

**For panework**, there are two steps:

1. **A PDF.** A module writes it, for example with `krilla`, and the user saves and prints it with the system's
   viewer. The dialog for saving files exists, so the shell needs no change. The module has to draw its content for
   the page by itself: what it hands over for the screen is made for one size and resolution.
2. **A print dialog in the shell.** Each system needs its own code. On Linux, the desktop portal takes a file and
   shows the dialog; the KDE desktop used here offers it. macOS can print a PDF through PDFKit. On Windows, no ready
   way to print a PDF was found: each page would be drawn as a picture first. None of this was tried.

The first step gives most of the use for little work.

## Suggestion: the shell as a provider of services

This was done in phase 11, for dialogs and the status line. What follows is the reasoning from before.

Dialogs, progress, status and settings would each need new functions in `HostApi`. Instead, the shell could provide
services of its own, such as `shell.dialogs`, through the `call_service` that exists. A module lists them in
`requires`, so their versions are checked as for any other service, and an older shell refuses the module with a clear
reason. One new message is needed, for answers that come later.

## Use case: a data historian

A desktop program for looking at measurements over time: charts, tables, a list of tags and alarms. The data comes from
Postgres, or from [bulkhead](https://github.com/jrobhoward/bulkhead).

**It would be possible on the NetBeans Platform**, which would supply the frame: windows, menus, settings and dialogs.
Charts and the connection to the data would come from elsewhere there too. VisualVM is an example with live charts of
its own. A similar existing program is the
[Data Browser of Control System Studio](https://control-system-studio.readthedocs.io/en/latest/app/databrowser/doc/index.html),
which is not built on NetBeans. It shows live and archived values in one chart, and asks the archive for reduced data
unless raw data is wanted. Both ideas are worth taking.

**On panework**, it is made of separate modules. They were built in phases 13, 15, 17 and 20:

| Module | What it does | Built from |
|---|---|---|
| Source | Keeps the connection. Answers which tags there are, and the values for a time range | `tokio-postgres`, or bulkhead's HTTP routes |
| Tags | Tree or list of tags. Selects them and starts drags | `egui_ltreeview`, selection, drag and drop |
| Trend | Chart of the tags that are dropped on it, live or in the past | `egui_plot` |
| Table | The same values as numbers, saved as CSV | `egui_table`, a save dialog |
| Alarms | List of alarms, with acknowledgement | The `control` app of bulkhead's `scada` example |

**What bulkhead had:** its `scada` example polls devices over Modbus, serves the current values over HTTP, and can
hold a request until something changes. It also has alarms. Apps can use Postgres. **What it lacked:** nothing was
found that stores old values. So phase 17 added an app that writes changes to Postgres.

**What panework lacked for this**, and when it came:

1. Several trends at once, so several windows of one kind. This was the largest gap. Phase 10.
2. A dialog for saving files, and a page for connection settings. Phases 11 and 14.
3. Menus of a panel that are not cut off at its edge. Phase 19, for the menu of what is selected. Other popups of a
   module still end at the edge of its panel.
4. An answer from a service that comes later, since the source must not wait for the database on the UI thread. Phase
   11.

### How fast charts and tables are

A throwaway module on egui 0.38 with `egui_plot` 0.39 and `egui_table` 0.12, in the real host without a window. Release
build, AMD Threadripper 1950X, Ubuntu 26.04, 1900 x 1000 points at 1 pixel per point. The pointer moves in every frame,
so the panel always draws. Up to 1000 frames each, one run. The work of the GPU is not included.

| Panel | p50, ms | p99, ms |
|---|---|---|
| 8 lines of 1,900 points, one for each pixel | 2.7 | 2.9 |
| 8 lines of 3,800 points, lowest and highest for each pixel | 4.1 | 4.3 |
| 8 lines of 100,000 points, not reduced | 28.9 | 29.2 |
| 8 lines of 1,000,000 points, reduced to the lowest and highest in every frame | 16.4 | 16.6 |
| 40 lines of 3,800 points | 22.2 | 24.6 |
| Table with 12 columns and 100 rows | 1.8 | 1.9 |
| Table with 12 columns and 1,000,000 rows | 2.1 | 2.5 |

- A chart with 8 lines misses the target of 2 ms for a typical panel, but fits well into the 16.7 ms of a frame at 60
  Hz. It costs this only while something changes.
- Data has to be reduced to about two points per pixel, in the database or on another thread, and only when the time
  range changes.
- Dozens of lines in one chart need another way, such as drawing with the GPU on a canvas. That was not tried.
- The number of rows hardly matters for a table, since only the visible ones are drawn.

## Crates that were checked

Licences were checked with `cargo deny` against `deny.toml`, including what each crate brings in.

| Crate | For | Result |
|---|---|---|
| `rfd` 0.18 | File dialogs | Accepted. On Linux it asks the desktop, without GTK |
| `egui_plot` 0.39, `egui_table` 0.12, `egui_commonmark` 0.27 | Charts, tables, Markdown | Accepted, for egui 0.38 |
| `tokio-postgres` 0.7 | Postgres | Accepted |
| `keyring` 3.6 | Passwords | Accepted |
| `fluent-bundle` 0.16 | Localization | Accepted |
| `muda` 0.22 | The system's menu bar on macOS | Accepted. On Linux it brings in GTK |
| `krilla` 0.8 | Writing PDF files | Accepted |
| `ashpd` 0.14 | The desktop portal on Linux: file dialogs that can be closed, and printing | Accepted |
| `mlua` 0.11, with Lua 5.4 included | Scripting | Accepted |
| `ureq` 3.6 | HTTP | Accepted without encryption. With it **refused**: root certificates under CDLA-Permissive-2.0, which is permissive but not in the list |
| `tray-icon` 0.29 | Tray icon, optional in phase 5 | **Refused**: it brings in `option-ext`, under MPL-2.0 |
| `nucleo-matcher` 0.3 | Search by name | **Refused** by its own licence, MPL-2.0 |
| `rhai` 1.28 | Scripting | **Refused**: it brings in `smartstring`, under MPL-2.0 |
| `wry` 0.58 | Web pages in a window | **Refused**: it brings in `option-ext`, under MPL-2.0 |
| `servo` 0.9 | Web pages as pictures | **Refused**: 85 of its crates are under MPL-2.0 |

## The order

The historian drives it: see "The roadmap from phase 10 on" in `PLAN.md`. The settings come before Postgres there,
since the connection needs a page for them.

## Sources

- [Print portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Print.html) of the Linux desktops
- [`PDFDocument.printOperation`](https://developer.apple.com/documentation/pdfkit/pdfdocument/printoperation(for:scalingmode:autorotate:)) of macOS
- [`PdfPage.RenderToStreamAsync`](https://learn.microsoft.com/en-us/uwp/api/windows.data.pdf.pdfpage.rendertostreamasync?view=winrt-26100) of Windows
