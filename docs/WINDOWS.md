# First run on Windows

**This file is temporary.** It is for the first trial on Windows, and goes away when panework is confirmed to run there.
The last section says what to do then.

On 2026-12-31, the project owner built panework on Windows 11 and opened its window. Later, they saw `scene` draw in it.
Nobody has gone through the checks below yet. Before that, on Linux, the compiler has checked the Rust code of the
shell, the modules and `libs/` for Windows, with clippy and with the tests. The C code was left out, and nothing was
linked. Everything below is for a computer with an x86-64 processor.

## Preparation

1. The [Build Tools for Visual Studio](https://visualstudio.microsoft.com/downloads/), with "Desktop development with
   C++". That has the linker, the Windows SDK and a C compiler, which `source` and `cluster` need for their encryption.
   CMake and NASM should not be needed.
2. [Git for Windows](https://git-scm.com/download/win).
3. Rust from <https://rustup.rs>, with the suggested toolchain, which ends in `-msvc`.

Then, in PowerShell:

```powershell
git clone -c core.autocrlf=false https://github.com/jrobhoward/panework.git C:\src\panework
cd C:\src\panework
cargo install --locked rustbridge-cli
```

The short path is on purpose: many programs on Windows can't use paths of more than 260 characters, and builds of C code
have long ones.

## Without a window

Each step builds on the one before:

```powershell
cargo build --workspace                  # does it link?
cargo test --workspace --locked          # do modules load as .dll files, on two egui versions?
cargo xtask bundle                       # do all modules build? The C code is in source and cluster
cargo xtask measure                      # frame times, memory and startup
```

All checks, also in the modules, need two older versions of Rust and one more tool:

```powershell
rustup toolchain install 1.95 1.99 --profile minimal
cargo install --locked cargo-deny
cargo xtask check
```

- Tests that draw with the GPU need Direct3D 12. One of them reads what its debug layer reports, and needs the optional
  feature "Graphics Tools" of Windows.
- Tests that need Postgres are skipped.
- On the first computer, 13 of the 18 tests in `historian_tests.rs` failed, and so did the tests
  `historian____no_database____charts_say_so_until_there_are_other_settings` of the shell and
  `page____both_connections_are_missing____status_line_has_both` of `source`. Probably, they did not wait long enough.
  Since 2027-01-01, they wait until the answers are there. On Linux, they pass even if `source` answers a second late and
  a connection is refused after two seconds. They were not run on Windows again yet, and the one of `source` never failed
  on Linux, so its reason is not certain.
- With other builds running, some tests of `source` also failed because something took too long.

## With a window

```powershell
cargo xtask run                                                  # bundles the modules and opens the shell
target\release\pw-shell.exe target\modules                       # the same, without building
target\release\pw-shell.exe --renderer opengl target\modules     # without wgpu
$env:WGPU_BACKEND = "vulkan"                                     # instead of Direct3D 12, until the next line
Remove-Item Env:WGPU_BACKEND
```

Notes and the layout are in `%LOCALAPPDATA%\panework`. `--state <directory>` keeps a trial apart from them.

The charts have calculated values at first, so the trial needs no server.

The steps with the test module need `pw.crashy` turned on in `Tools/Modules…`, and the program started again.

| # | Check | Result |
|---|---|---|
| 1 | The window opens, and text is sharp. The menu bar has no "Problems", and the log has no errors | |
| 2 | The window can be moved, resized, maximized and closed, also with Win+Left, Win+Up and Alt+F4. Nothing flickers or stays black while it is resized | |
| 3 | After a restart, the window has the same size, or is maximized again. Notes and panels are as they were | |
| 4 | Typing in `notes` works, with Shift, arrows, Home and End, and with accents such as é. With a keyboard that has AltGr, its characters can be typed too, such as @ and € | |
| 5 | Ctrl+C, Ctrl+X and Ctrl+V work in `notes`. Several lines copied to Notepad and back are still the same lines, without empty ones in between | |
| 6 | The wheel and a touchpad scroll at a sensible speed | |
| 7 | Tabs can be dragged, docked elsewhere, moved into a floating panel, and minimized into the strip at the bottom | |
| 8 | `Tools/Crash the test module` stops only that panel. The notes can still be edited | |
| 9 | F10 opens the menus, and the arrow keys, Enter and Escape work in them. Afterwards, typing goes on in the note. Alt alone does not disturb it | |
| 10 | Ctrl+Shift+P opens the search for commands. Shift+F10 and the Menu key open the menu for what is selected | |
| 11 | `File/Save note as text file…` opens the dialog of Windows above the window, with a name. The file has the note's text, and the dialog asks before it replaces a file | |
| 12 | While that dialog is open: does the rest of the window still react? Either is fine, but `GAPS.md` only guesses it | |
| 13 | A changed note in a tab of its own, then the X of the window: the shell asks, and names the note | |
| 14 | `Tools/Options…`, "As the system": the colors follow the light or dark mode of Windows, also when that changes meanwhile | |
| 15 | `View/Tags`, and a double click on a tag: a chart opens. The wheel zooms, dragging moves it, and the times are in the local time zone | |
| 16 | `View/Values`, then "Save as CSV…": a spreadsheet can open the file | |
| 17 | With a scaling of 150% in the settings of Windows, everything has the right size and stays sharp | |
| 18 | Two monitors with different scaling: the window looks right after it moves from one to the other. After a restart, it is on a monitor that exists, and no larger than it | |
| 19 | Japanese input, if it is installed: the list of suggestions opens near the cursor. The characters show as boxes, since the font does not have them, but a note saved as a text file has the right ones | |
| 20 | While nothing changes, the Task Manager shows no work of panework | |
| 20a | `Tools/3D scene`: the cubes show and turn, also while the tab is dragged, docked elsewhere and resized. Nothing flickers | |
| 21 | 1, 2 and 4 again with `--renderer opengl` | |
| 22 | `target\release\pw-shell.exe --program programs\historian\program.json target\modules` has the title Historian, and its icon in the title bar and the taskbar | |

Most of what is left does not depend on the system. `LINUX.md` has it, in the rows 14 to 50 and 66 to 82.

## With the servers on another computer

Postgres and the node of bulkhead can stay on the Linux computer, if that has an SSH server. Windows has the program
`ssh`. As long as this runs, both can be reached as if they were on the Windows computer, and the connection is
encrypted:

```powershell
ssh -N -L 5432:127.0.0.1:5432 -L 18080:127.0.0.1:18080 <user>@<linux computer>
```

Postgres needs a user with a password for this, as in row 54 of `LINUX.md`, with the rights from `POSTGRES.md`.
`BULKHEAD.md` has the setup of the node.

| # | Check | Result |
|---|---|---|
| 23 | In the options, on the page "Historian", "A Postgres database" with the server `localhost`, the user and the password, and "Connect": the page says "Connected.", and `View/Tags` lists the tags of the database | |
| 24 | After a restart, there is a connection without entering the password again. The Credential Manager of Windows has an entry for "panework historian" | |
| 25 | The address `127.0.0.1:18080` and "Connect to bulkhead": a chart with "Now" turned on goes on with new values | |
| 26 | `ssh` ended with Ctrl+C: the status line says that there is no connection, and the window reacts as before. With `ssh` started again, both go on without help | |
| 27 | `Tools/Modules…`, `pw.crashy` turned on, the shell started again. `View/Crashy`, then "Open a web page": the browser opens it. "Open a file, which is refused" does nothing | |
| 28 | The entries in the menus that came with phase 21: numbers 85 to 91 in `LINUX.md` | |
| 29 | The text editor: numbers 94 to 98 in `LINUX.md`. A file with line ends of Windows keeps them | |

The modules `cluster` and `topology` are not part of this trial.

## What is known not to work

- `scene` can only draw with Direct3D 12, which is the default. With `--renderer opengl` or another `WGPU_BACKEND`, it
  says that it can't.
- The libraries of modules are unpacked to `%TEMP%`, into directories with names that begin with `rustbridge-`. They
  stay there. Without a running panework, they can be deleted.
- Started from the Explorer, the program opens a console window too, with the log.
- A dialog for files stays open if its module fails.
- The window is at most as large as one monitor.
- Characters outside Latin, Greek and Cyrillic show as boxes.

`GAPS.md` has the rest.

## If something fails

- **`link.exe` is not found:** the C++ part of the Build Tools is missing. After it was installed, a new terminal is
  needed.
- **"Access is denied" while building:** panework is still running. Windows does not replace a program that runs.
- **A module can't be loaded:** the menu bar has "Problems" then, which says why. Antivirus programs and rules of a company can block
  new libraries in `%TEMP%`.
- **The window does not open or stays black:** `--renderer opengl`, or another `WGPU_BACKEND`.
- **Tests fail because something took too long:** on Windows, a connection to a port where nobody listens fails only
  after about two seconds, and short waits take up to 16 milliseconds. Some tests may expect less. This was not tried.

This keeps the log in a file:

```powershell
$env:NO_COLOR = "1"
target\release\pw-shell.exe target\modules | Tee-Object panework.log
```

## When it works

1. The results go into `FINDINGS.md`: the computer, its graphics card, the version of Windows, the output of
   `cargo xtask measure`, and what failed. Checks that were left out are named there too.
2. `CLAUDE.md`, `GAPS.md` and the open tasks "The same on Linux and Windows" in `PLAN.md` are brought up to date.
3. This file is deleted, with the mention of it in `FINDINGS.md`.
