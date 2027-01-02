# Known limitations

- `search` gets all notes again after every change, such as each letter typed into a note. That is slow with
  many or very long notes.
- There is one selection for the whole shell, of at most 1 MiB. Every loaded module can read it.
- Two modules that both set the selection in response to a change take turns without end. The shell stays
  usable, but never goes idle.
- Deleting a note can't be undone, and the shell does not ask first. Changes in a tab of that note are lost with it.
- If a note was changed elsewhere while a tab has changes too, saving the tab replaces the other ones. The tab says so.
- A panel that is slow because it waits for a service of another module is named as the slow one itself.
- A drag can't scroll a panel or bring a tab to the front, so both panels have to be visible. Nothing can be
  dragged to other programs.
- Files can be dropped only on macOS. On other systems the shell does not find out which panel they are
  dropped on, and ignores them. Files whose path is not Unicode are ignored too.
- Modules can draw with the GPU on macOS, on Windows with Direct3D 12, and on Linux if the graphics driver has
  Vulkan 1.3 or later. The shell has to run on wgpu. On Windows it uses Direct3D 12 unless `WGPU_BACKEND` names
  something else, and then modules can't draw. There is no replacement drawn
  by the CPU, and the manifest can't say that a module needs it. The panel says so itself.
- The GPU has no walls between modules. One that hangs it, or changes a texture that is not its own, affects
  the whole shell. What happens if the GPU is lost was not tried.
- On Windows, a module that turns on Direct3D's debug layer removes the shell's device. `Canvas` does not do that, but
  a module with a wgpu instance of its own can, in a debug build. Nothing checks this.
- On Linux, a module must use the shell's GPU queue only while its panel is drawn, and only on that thread. Nothing
  checks this. A canvas that is kept for longer can't be drawn into: wgpu reports an error.
- On Linux, modules should not use `DepthBiasState::clamp`. wgpu 31 offers it, but the shell's wgpu 30 does not turn
  it on.
- The first frame of a panel that uses the GPU holds up the window while it sets that up.
- What a service returns can be one frame out of date in the modules that use it.
- A panel shows old content if something other than input changes it, such as a thread or a file, and its
  module does not call `Waker::wake`.
- A service call that hangs freezes the shell, like any other code of a module. Services that need time can answer
  later, but nothing makes them do so.
- A request to a service can't be taken back. The answer comes all the same, and the caller has to ignore it. This also
  goes for dialogs: only the user can close one, unless the module fails.
- A question of a module has only text and buttons. For anything more, such as a text field, the module needs a panel.
- On macOS and Windows, the system's dialog for files stays open if its module fails. What the user chooses is ignored.
  The rest of the window probably can't be used while it is open. This comes from reading the code of `rfd`, and was not
  tried.
- On Linux, the desktop shows the dialog for files, by way of the XDG desktop portal. Without a portal, the module gets
  an error. Only the one of KDE Plasma was tried.
- Files whose path is not Unicode can't be chosen in a dialog.
- Cancelling a task only tells its module. If that does not stop, the task stays in the status bar, and the shell can do
  nothing about it.
- The shell closes without asking while a task runs, and its thread ends in the middle of what it does.
- If a module fails, its task vanishes from the status bar, but a thread that it started goes on.
- A notification that is gone can't be read again. There is no list of old ones.
- Notifications cover the lower right corner of the window, and what is below them can't be clicked.
- The menus show a shortcut also while the panel with the keyboard has taken its keys. The menu item still works.
- `editor` opens only files in UTF-8, and none of more than 64 MiB. It does not wrap long lines. It reads and writes files
  while the shell waits, which holds up the window on a slow network drive. Changes that are not saved are lost if the
  program crashes.
- `editor` can't replace what it finds. To go to a line by its number, the keys of Vim are needed.
- `editor` looks once a second whether another program has changed a file, by its size and time. A change that leaves both
  as they were is not noticed.
- With the keys of Vim, `editor` uses input methods, as for Japanese, only in insert mode. So nothing can be typed with one
  after `/`. Pasting works there. What is missing of Vim is in the documentation of the module.
- The colours in `editor` come from a table for each language, and not from its grammar. Some things have none, or a wrong
  one: functions, code within Markdown or HTML, `${…}` in texts, regular expressions, and `<<` in a shell. Lines longer than
  2,000 bytes have colours only at their start. After a jump far into a large file, the colours come a moment later.
- `editor` tells a screen reader only that there is a text, not what is in it.
- `notes` writes a text file while the shell waits. On a slow network drive, that holds up the window.
- Any module can run any command of another one, and read what a service returns. A service learns the ID of the module
  that calls it, but a module can have any ID that no other one has. A module doesn't learn who runs its commands.
- Turning a module off or on counts only when the program starts again, and the user has to start it. The data of a
  module that is off stays where it is, and nothing in the program deletes it.
- Of a module that is off, only its panels keep their places. If its file is removed from the directory, they don't.
- Data of modules is saved 30 seconds after a change and when the shell closes. A crash of the shell or of
  a module can lose the changes since then. If two shells run at once, the last one to save wins.
- Saved data is not encrypted.
- Tabs that don't fit have no scroll bar, because of a fault in egui_dock 0.23. The mouse wheel scrolls them.
- A floating panel can't leave the shell's window. To use two monitors, that window has to be stretched across both.
- Tabs that are together can only be minimized together, and a floating window only as a whole. To minimize one panel
  alone, it has to be dragged out first.
- A saved layout has the places of panels, but not what is in them. A chart that was changed stays changed in all
  layouts that have it.
- Copies of panels that are hidden, because only another layout has them, count towards the limit of 100 copies.
- If changes in a copy are discarded, it is taken out of all saved layouts.
- On X11, KWin keeps a window on one monitor when it gets larger while the program runs. A layout across two monitors
  only gets its size there if the program starts with it. On Wayland, switching works too.
- Layouts belong to the account of the operating system. Operators who share one also share its layouts.
- A floating panel can cover the strip with the minimized panels, as it can cover the status bar. The View menu brings
  panels back too, except for copies, which are not in it.
- A minimized panel that was docked comes back beside its old neighbours, with the same share of their room. If that
  room changed in the meantime, the panel has another size than before. If none of them is docked any more, it goes where
  its manifest wants it.
- Without `--trusted-key`, bundles are not checked for who made them. Whoever can write to the modules
  directory can then run code in the shell. The shell logs a warning.
- Modules are found when the shell starts. Changes to the directory need a restart.
- If the directory has several versions of a module, the newest is used, unless the user has chosen another file in
  `Tools/Modules…`. That choice stays when a newer version comes. If the newest needs something that is missing, an older
  one does not take its place. Two files with the same version are a problem, and the one whose name comes first is used.
- Loading a module holds up the window, for about 0.15 seconds on the one Mac that was measured. With 20
  modules shown at the start, that is 3 seconds. `FINDINGS.md` has the cause and a way out.
- Each loaded module keeps 4 files open on macOS. The usual limit there is 256 for a program, so the shell
  can run about 60 modules at once. More of them fail to load, and are listed as problems.
- Libraries are unpacked to a temporary directory. On Windows, or if the shell is killed, it stays there.
- No system has been tried completely by a person. On macOS with Apple Silicon, phases 1 to 4 and 6 were tried by hand,
  and `scene`. On Linux, the tests pass on one computer, and phases 10, 13, 14 and 17 were tried by hand. `LINUX.md`
  lists what is left to try. On Windows, the shell was built and opened on one computer, and `scene` was drawn. Some
  tests failed there, and were not run there again since they were changed. `WINDOWS.md` has them, and lists what is left
  to try.
- The historian was not tried by hand on macOS or Windows. On Windows, `source` was built and its tests ran. Whether it
  was ever built on macOS was not recorded. It needs the C library `aws-lc` for its encryption.
- Links and Markdown in panels were not tried on macOS or Windows.
- Once a panel has the keyboard focus, Tab stays in it. F6 and Shift+F6 move on to the next panel and
  to the shell. Modules never see these keys.
- On Linux, a module that makes a Vulkan instance of its own on another thread could crash the shell, since the loader
  does not always survive that. This was only seen in tests. `Canvas` uses the shell's instance.
- A chart shows 8 tags at most, since there are no more colours that are easy to tell apart.
- A chart follows the current time only while "Now" is on. It asks for all of its values again each time that it moves,
  every 1 to 5 seconds. `table` does the same if that chart was used last. Once they follow the time, each goes on for
  itself, so the two can be a few seconds apart.
- `table` shows up to 5000 values of a tag, and saves up to 50,000 in a file. With more, a row has the lowest and
  highest of several values. CSV files are always in UTF-8 with commas and decimal points, whatever a spreadsheet
  expects. LibreOffice 26.2 read the times as dates in a trial. Others were not tried.
- For more than 500,000 calculated values of a tag in one request, `source` leaves some out, so a short peak can be
  missing in a chart of several days. That does not happen with a database.
- `source` reads only the tables that `docs/POSTGRES.md` describes. All charts share one connection, so a slow answer
  delays the others. The server gives up after 30 seconds. A server that vanishes without a word is noticed after about
  40 seconds.
- Of the tables in Postgres, `source` can change only the unit and the description of a tag. Tags can't be added,
  renamed or deleted in the shell. Others who have a chart open see a new unit only when it asks for values again.
- Tags that are only known from bulkhead have no unit, and the page for them can't add one before they are in the
  database.
- What was typed as a property and is still in its field is lost if the program is closed, or if the page is never shown
  again. If several tags are selected, their properties are not shown.
- Current values from bulkhead have no times of their own, are kept in memory only, and come over HTTP without encryption.
  `BULKHEAD.md` has all limits.
- `cluster` needs the key of an operator of bulkhead, which can also stop, replace and remove apps. bulkhead has no key
  that can only read. `CLUSTER.md` has all limits.
- `cluster` can be built only with Rust 1.99 and with the repository of bulkhead on GitHub. Whether it was ever
  built on macOS or Windows was not recorded.
- An alarm is only heard of while the program runs, within about a second. There is no sound, and nothing outside of the
  window: if that is minimized or covered, nobody sees the notification.
- A notification of an alarm stays until it is closed, also if somebody acknowledges the alarm elsewhere.
- The password of the database was only kept with GNOME Keyring in a trial. KWallet, macOS and Windows were not tried.
- Encrypted connections were only tried with a server on the same computer, and with certificates from a file. A server
  whose certificate the system trusts was not tried. The module can't prove who it is with a certificate of its own.
- A gap for which the database has a single NULL is not seen in a chart of a long time range.
- Tests of a module with the harness of the SDK know nothing of its looks, its speed, its library or the GPU, and what
  other modules answer is made up by the test. `TESTING.md` has more.
- Other repositories can't test several built modules together yet. The helpers for that expect this repository.
- The shell keeps the size of its window, but not its place. The system decides where it opens. On Wayland, a program
  can't know where its window is. On other systems it could, but the shell does not do it.
- If the shell's window gets smaller, floating panels move so that they stay within it. They don't go back when it gets
  larger again.
- If the monitors are others than at the last time, a window that is too large for them gets smaller. On Wayland, this
  can be wrong for monitors that are turned by 90 degrees, or have different scales such as 125 % and 150 %, because
  winit does not say enough about them. With the same monitors as before, the size is not touched.
- On macOS, egui does not say whether the window is maximized, so it starts as a large window instead. A window in full
  screen starts as a normal one on all systems. On Windows and macOS, the window is at most as large as one monitor.
- The options are a window within the shell's window. They can't be moved to another monitor alone.
- Settings are only kept with the rest of a module's saved state. They can't be exported, and nothing sets them for all
  users of a computer.
- The Problems menu names slow panels, but not slow pages in the options.
- On Wayland, the icon from `program.json` is only in the About window. The desktop shows the one of an installed
  `.desktop` file, and the shell does not install one.
- On Linux, "As the system" needs a desktop that says through the XDG desktop portal whether it is light or dark.
  Without that, or without a preference, it means dark. Only KDE Plasma 6 was asked so far.
- The menus lack entries that most programs have, such as `Help/Check for updates…`. `CONVENTIONS.md` has the list.
- Files can only be opened from the menus. The program takes no names of files when it is started, the desktop does not know
  which files it opens, and a file that is dropped beside a panel that takes files does nothing. If several modules open a
  kind of file, the user can't choose one.
- On macOS, the system shows the desktop with F11 unless that is changed in its settings. `View/Full screen` does not need
  the key. Full screen is not kept for the next start.
- The menu for a text field does not open with Shift+F10 or the Menu key, and not for text that can only be read. `Edit/Copy`
  copies that, but it can also be clicked if nothing is selected.
- Menus have no letters to press, such as Alt+F for File. On most Macs, F10 needs the Fn key.
- The search for commands does not forgive typing errors, does not know other names for a command, and does not list
  those that can't be used at the moment.
- The user can't change shortcuts. If two modules want the same one, the order in which they are found decides, or the
  user in `Tools/Modules…`. The other command has none then.
- `notes` can't find text within a note. Find works in `search`.
- In `notes`, Undo and Redo can be clicked even if there is nothing to undo.
- For Undo in the menu, a text field needs some code in its module. Without that, only the keys work.
- A shortcut takes its keys from all panels, also from one that uses them itself. That panel is not told.
- A shortcut with a digit was not tried on keyboards that need Shift for digits, such as French ones.
- A module with one small panel takes about 11 MB, and each further panel about 4 MB. A closed panel keeps
  its memory, unless it is a copy of a panel that can be open several times. Its module stays loaded.
- Popups and menus that a module draws itself can't reach beyond its panel. One that is larger than the panel is cut
  off. The menu for what is selected can, since the shell draws it.
- The menu for what is selected has only commands of modules and "Properties", without submenus. Only `notes`, `tags`
  and `trend` have one. Text fields have another one, with Copy and Paste.
- That menu opens with the right button of the mouse, a long touch, Shift+F10 or the Menu key. With a key, it opens in
  the corner of the panel, and not at the selected item, since the shell does not know where that is.
- Not passed on to modules: pasted images and middle-click paste. Not passed on to the shell: copied images and the
  selection for middle-click paste.
- Two fingers zoom in a panel only if the first finger on the screen is in it too. Another one can be resting elsewhere.
- Moving two fingers apart on a touchpad zooms only on macOS. winit 0.30 does not tell of it on the other systems.
- A repaint requested on a clone of a module's egui context, from another thread, does not wake the
  shell. `Waker::wake` does.
- On macOS, Cmd+Q probably ends the shell without asking about changes that are not saved. winit's menu ends the program
  directly. This comes from reading its code, and was not tried. Closing the window asks.
- If the window is minimized when it is told to close, the question waits in it unseen until the window is shown.
- Changes in a tab that are not saved are lost if the shell or the module crashes, or if the system ends the shell.
- Screen readers cannot see inside module panels. `PLAN.md` has what it would take, in section 9.
- The fonts are Roboto and, for monospaced text, JetBrains Mono, both only in their regular form. Characters outside
  Latin, Greek and Cyrillic, such as Japanese, show as boxes.
- Bundles and the program don't bring the licences of the fonts and crates in them. Who passes them on to others has to
  add these, for JetBrains Mono `crates/pw-fonts/assets/OFL.txt`. `rustbridge bundle create` has `--notices` for that.
- In Markdown (`panework::markdown`), bold text only has a stronger colour, since there is no bold font. An image is
  only a red warning sign. Links to another place in the text, or to another file of the module, do nothing. Cells of
  tables don't wrap. With egui 0.38, a table that is wider than the panel scrolls sideways. This was not tried with
  egui 0.35. So lists are better for panels at the side.
- A text in `Help/Documentation` can't link to another one, and F1 opens the text that was shown last, not the one for the
  panel that is used. There is no search in the texts. Each can have 100,000 bytes. A text like that, full of short
  lines, can slow the whole window down while it is shown.
- A module can open a web page only while one of its panels is drawn, and not from a command, such as one in the menu
  "Help". If it opens several in one frame, only the last one counts. The user is not told when an address is refused.
- Links can't be dragged to other programs.
- On Wayland, compositors that leave title bars to the application, such as GNOME, may show the window
  without one: the winit feature that draws it is off. Not tested.
