# Conventions of the user interface

How a program built on panework should behave, for the shell and for modules. It is meant for programs that are used
with a mouse and a keyboard for hours, as desktop programs were before touch screens and web pages set the style.

Written on 2027-01-01. The column "Today" says what the shell has. What is missing is planned as phase 21 in `PLAN.md`,
unless it says otherwise.

## Where they come from

| Guide | Limits |
|---|---|
| [Windows: menus](https://learn.microsoft.com/en-us/windows/win32/uxguide/cmd-menus) | Written for Windows 7 |
| [GNOME 2: standard menus](https://bluesabre.github.io/gnome-2-hig-book/menus-standard.html), [kinds of menus](https://bluesabre.github.io/gnome-2-hig-book/menus-types.html) | From 2002 to 2010. GNOME of today has no menu bars |
| [KDE: common menus](https://docs.kde.org/stable_kf6/en/khelpcenter/fundamentals/menus.html), [layout and navigation](https://develop.kde.org/hig/layout_and_nav/) | Current |
| [Apple: the menu bar](https://developer.apple.com/design/human-interface-guidelines/the-menu-bar.md) | Current. Only the first part was read |
| JetBrains: [notifications](https://plugins.jetbrains.com/docs/intellij/notifications.html), [components](https://plugins.jetbrains.com/docs/intellij/components.html) | Current. Only an overview was read |

Two of them are old on purpose: they describe the kind of program that is meant here. Where the guides disagree, the
text says what was chosen.

## The menus

Entries in this order. A line in the menu separates the groups. "Module" means that modules add such entries.

| Menu | Entry | Keys | Today |
|---|---|---|---|
| File | New: a submenu, with one entry for each kind of thing | | Module, as `File/New/Note` and `File/New/Text file` |
| | Open…, and Open recent: a submenu | Ctrl+O | Yes, if a module opens files |
| | Save | Ctrl+S | Yes |
| | Save as… | Ctrl+Shift+S | Yes, for panels that can do it |
| | Close | Ctrl+F4 | Yes |
| | Exit, on macOS Quit | Ctrl+Q | Yes |
| Edit | Undo, Redo | Ctrl+Z, Ctrl+Shift+Z or Ctrl+Y | Yes |
| | Cut, Copy, Paste, Select all | Ctrl+X, C, V, A | Yes |
| | Find | Ctrl+F | Yes |
| View | The panels, and Properties | | Yes |
| | Layouts, Minimize, Reset layout | | Yes |
| | Larger, Smaller, Normal size | Ctrl++, Ctrl+−, Ctrl+0 | Yes |
| | Full screen | F11 | Yes |
| Tools | Entries of modules | | Module |
| | Modules… | | Yes |
| | Options… | Ctrl+, | Yes |
| Help | Documentation | F1 | Yes. `Help/Charts` opens the text of `trend` in a panel too. It stays as the example of Markdown in a panel, until another module has one |
| | Keyboard shortcuts | | Yes |
| | Find command… | Ctrl+Shift+P | Yes |
| | Check for updates… | | Missing. Comes with updates from a folder |
| | About | | Yes |

Modules can add menus of their own between Tools and Help, such as `Cluster`.

**Where the guides disagree:**

- **Ctrl+W** closes a document in GNOME and KDE. Text fields of egui delete the word before the cursor with it, so a slip
  would close a tab. Ctrl+F4 has no such conflict. On macOS, it is Cmd+W.
- **Options** is the name on Windows, under Tools. GNOME 2 has Preferences under Edit, KDE a menu Settings, and macOS
  Settings in the menu of the program. panework stays with `Tools/Options…`.
- **The menu of the program on macOS** has About, Settings and Quit. The shell draws its menu bar in the window on all
  systems, so they stay where they are. A real menu bar on macOS is possible with the crate `muda`, and not planned.

## Rules for menus

- **What can't be used now is disabled, and not hidden.** All four guides say so for the menu bar. So entries stay where
  they are, and can be learned. In the menu for what is selected, such entries are left out.
- **What does not exist is not there.** A disabled entry says "not now", and makes the user look for what is missing. So
  nothing is added before it works.
- **"…" at the end** says that something more is asked before anything happens. "Delete note" has none, "Save as…" has
  one. Windows wants none for Options and About, macOS and KDE do for the former. panework has `Options…` and `About`.
- **Letters to press** (Alt+F for File): Windows and GNOME want one for each entry. Missing today; menus open with F10.
- **Shortcuts are in the menu**, beside the entry. Common ones keep their usual meaning. A module should not take a
  shortcut for something rare.
- **Exit is last in File**, and asks if something is not saved.

## The menu for what is selected

A right click, a long touch, Shift+F10 or the Menu key open it.

- First what a double click does, then other commands, then Cut, Copy and Paste, then Delete, and Properties last.
- At most about ten entries, and no submenus.
- **Nothing is only there.** Each of its commands is also in the menu bar, since this menu is easy to miss.
- Everything that can be selected has one. Today that is so in `notes`, `tags` and `trend`.
- Text fields have one too, with Cut, Copy, Paste and Select all. The shell shows it, so modules need nothing for it.

## Telling the user something

- **A dialog only if nothing can go on without an answer.** All else is a notification or the status line. JetBrains has
  this as a leading principle.
- A question names what happens on its buttons, such as "Discard", and not "Yes".
- A problem stays visible until it is solved or read. So problems have a menu, and alarms don't vanish by themselves.

## Options

- Changes count at once, without OK. Something that could lock the user out, such as a connection, has a button.
- What is rarely changed belongs there, and what is often changed into a menu or a panel.

## What a module should do

1. Put commands into the standard menus. A menu of its own makes sense for several commands that fit nowhere else.
2. Put new things under `File/New`, with a name such as "Note", and not "New note".
3. Use the standard commands for Save, Undo, Redo and Find, and not shortcuts of its own.
4. Take colours from egui's style, and not fixed ones. Otherwise a theme can't change them.
5. Offer everything without the mouse too.
6. Explain itself in Markdown files that the manifest lists under `docs`.

Rules 1, 2 and 6 could be checked when a manifest is read. Nothing does that today.
