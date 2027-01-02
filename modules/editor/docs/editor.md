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

## Options

`Tools/Options…` has a page for the editor with the size of the text and the width of a tab. They count for all files. In a
text that is indented with spaces, the width is also how far `Tab` indents a line.

## Keys

- `Ctrl` with the arrows left and right goes from word to word. `Ctrl+Home` and `Ctrl+End` lead to the start and the end.
- `Home` goes to the first character of the line, and from there to its very start.
- With `Shift`, all of these select. So does dragging with the mouse. Dragging at the line numbers selects whole lines.
- `Tab` indents the selected lines, and `Shift+Tab` takes that back. Without a selection, `Tab` adds spaces up to the next
  level. In a file that is indented with tabs, it adds a tab.
- `Ctrl+Z` takes back the last change, and `Ctrl+Shift+Z` does it again.

`Tab` does not lead out of the text. `F6` goes on to the next tab.
