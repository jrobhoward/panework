# Text editor

Shows text files with line numbers, and edits them. Each file has a tab of its own.

## Open and save

- `File/Open…`, or `Ctrl+O` (`Cmd+O` on a Mac), opens a file. `File/Open recent` has the last ones.
- `File/New/Text file` begins a new text. It gets a place when it is saved.
- `File/Save`, or `Ctrl+S`, saves the text. Until then, the tab has a mark, and the program asks before it closes the
  tab.
- `File/Save as…`, or `Ctrl+Shift+S`, saves it in another file. The tab belongs to that one then.

If another program changes the file, the tab shows the new text. If there are changes that are not saved, a line above the
text says so, and the program asks before it replaces the file.

The files that were open are there again when the program starts, each with its cursor.

Files have to be in UTF-8, and smaller than 64 MiB. Line ends as on Windows stay as they are.

## Find

`Edit/Find`, or `Ctrl+F`, opens a line above the text. While something is typed there, the cursor goes to the first match.
`Enter` or `F3` goes to the next one, and with `Shift` to the one before. `Escape` closes the line, and `F3` still works
then. Capital letters count only if there is one in the field. A match is always within one line of the text.

## Colours

Comments, texts, numbers, keywords, types and names have colours of their own, in these kinds of files: Rust, TOML, INI, JSON,
YAML, Markdown, HTML, XML, Python, shell, C, C++, C#, Java, Kotlin, Swift, JavaScript, TypeScript, Go, SQL, CSS, Make, CMake,
Docker, Lua, WGSL and GLSL. The end of the file's name decides, such as `.rs`. They follow light and dark of the program.

## Options

`Tools/Options…` has a page for the editor with the size of the text, the width of a tab and the keys of Vim. They count
for all files. In a text that is indented with spaces, the width is also how far `Tab` indents a line.

## Keys

- `Ctrl` with the arrows left and right goes from word to word. `Ctrl+Home` and `Ctrl+End` lead to the start and the end.
- `Home` goes to the first character of the line, and from there to its very start.
- With `Shift`, all of these select. So does dragging with the mouse. Dragging at the line numbers selects whole lines.
- `Tab` indents the selected lines, and `Shift+Tab` takes that back. Without a selection, `Tab` adds spaces up to the next
  level. In a file that is indented with tabs, it adds a tab.
- `Ctrl+Z` takes back the last change, and `Ctrl+Shift+Z` does it again.

`Tab` does not lead out of the text. `F6` goes on to the next tab.

## Keys of Vim

With this option, a text begins in normal mode, in which the keys are commands. The line below the text shows the mode, and
a command that is not complete yet.

| Keys | What they do |
|---|---|
| `h j k l`, arrows | Go by one character or line |
| `w b e`, `W B E` | Go by words |
| `0 ^ $`, `Home`, `End` | Go to the start, to the first character or to the end of the line |
| `gg`, `G`, `12G` | Go to the first line, the last one, or line 12 |
| `f t F T` with a character, `;` `,` | Go to that character in the line, and again |
| `{ } %` | Go to the next empty line, or to the other bracket |
| `Ctrl+F Ctrl+B`, `Ctrl+D Ctrl+U` | Go by a page or half a page |
| `i a I A o O` | Insert text. `Escape` ends that |
| `d c y > <` with a way to go | Delete, change, copy or indent up to there. `dd` and so on take the line |
| `x X D C s S Y` | Short for `dl dh d$ c$ cl cc yy` |
| `p P` | Put in what was deleted or copied last, also from another file |
| `r ~ J` | Replace a character, switch its case, or join two lines |
| `v V` | Select characters or lines. The commands then work on that, with `o` for the other end and `u U` for the case |
| `u`, `Ctrl+R` | Undo and redo |
| `.` | Does the last change again |
| `/ ?` with a text and `Enter` | Search forward or back. `n` and `N` go on, and `* #` search for the word at the cursor |
| `:w :q :wq :q!`, `ZZ ZQ` | Save, close the tab, both, or close it without the changes |
| `:12 :$` | Go to line 12, or to the last one |

After `d c y > <` and while something is selected, `iw` stands for the word at the cursor, and `aw` for the word with its
spaces. The same goes for `W`, `p` (paragraph), quotes, and the brackets `( [ { <`, as in `ci(`.

Selecting with the mouse begins visual mode too. Most commands take a number, as in `3dd` or `d2w`. `y` also copies to
the clipboard. What other programs have copied comes with `Ctrl+V`, and not with `p`.

A search ignores capital letters unless there is one in what is typed, as `Edit/Find` does. It looks for the text as it is,
without signs for patterns. `:q` asks about changes, as closing the tab does. There are no other commands with `:`, such as
`:s`, and none that wait for a search, such as `d/`. Registers with names, marks, macros and splits are missing too.

These keys with `Ctrl` are commands only in normal mode. Elsewhere, they are the shortcuts of the program: `Ctrl+F` opens
`Edit/Find` then. On a Mac, Vim has `Ctrl`, and the shortcuts have `Cmd`.
