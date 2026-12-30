# How iceoff is put together

Eighteen crates, each knowing nothing of the ones below it in this list:

| Crate | What it knows |
| --- | --- |
| `crates/doc` | What a document is and every way of changing it: typing, input methods, lists, tables, undo. No fonts, no windows. |
| `crates/calc` | What a workbook is: cells, over 300 functions, what has to be reckoned again when one cell changes, number formats, rows put in and taken out, undo. A formula keeps the words a person wrote; only the places in it change. |
| `crates/typeset` | Where each letter of a paragraph stands: line breaks, the air between Chinese and Latin, marks that hang. It is given measured letters and gives back places. |
| `crates/web` | What Word, Google Docs, Excel and web pages put on the clipboard, read into blocks, and blocks written the same way. |
| `crates/ai` | How to ask the person's own AI through [AnyOwl](https://github.com/limulidae/AnyOwl) on their computer, and how a passage becomes a question and an answer becomes blocks. |
| `crates/pdf` | Pages made into a PDF that is also a document: chapters, links, and words that can be read out. |
| `crates/press` | How to hand a PDF to a printer: by CUPS on Mac and Linux, by drawing its pages on Windows. The one crate that may be unsafe, in one file, because Windows' printers can only be spoken to that way. |
| `crates/office` | What the files of Word, Excel and PowerPoint have in common: a zip of XML whose pieces go back as they came. |
| `crates/word` | Word files. What nobody touched goes back letter by letter; what iceoff cannot change is shown and stays in its place; tracked changes are wet ink. `cargo run -p iceoff-word --example round FILE…` opens files, changes every paragraph in five ways, and says what does not come back. |
| `crates/chart` | Charts: what is in one, and where each line, bar and word of it goes. It knows of no window and no page; whoever has something to draw on draws its shapes. |
| `crates/excel` | Excel files. Rows nobody touched, charts and pictures nobody changed and all that is not known here are copied from the file; what says where it belongs goes along when rows and columns do. `ICEOFF_SHEETS=FOLDER cargo test -p iceoff-excel -- --nocapture` tries every workbook in a folder. |
| `crates/slides` | What a presentation is: pages, what lies on them and what they take from their layout, tables whose cells reach over others, and how every shape PowerPoint knows is drawn. |
| `crates/power` | PowerPoint files. What nobody touched is copied, and of what was changed only what differs is written. `ICEOFF_DECKS=FOLDER cargo test -p iceoff-power -- --nocapture` tries every presentation in a folder. |
| `crates/sketch` | Reads what a page of points says (numbers, days, steps, one thing against another) and draws it as ordinary shapes, each box of words tied to the words it shows. `cover.rs` makes the first page. Its icons are by [Phosphor](https://phosphoricons.com) (MIT). |
| `crates/meta` | Old Windows drawings (WMF and EMF), as they are found in presentations, played back as shapes. |
| `crates/awake` | Keeps the screen on while something is shown, on each system in its own way. |
| `crates/settle` | How iceoff comes onto a computer, is kept new there, and leaves it again. What people download is iceoff itself, and there is one place for it. |
| `crates/app` | The window. It measures letters, paints the sheet, and hears the keyboard and the mouse. |

Beside them, `crates/ximtext` reads what Chinese, Japanese and Korean input methods send on Linux, in place of a crate of GPUI's that does not know Big5.

In `crates/app`:

- `writer.rs` is the sheet a person writes on: what each key does and where it leaves the caret.
- `sheet.rs` lays blocks out, each only once. A letter typed changes one block, so a long document costs no more than a short one. What is off the screen is laid out a little at a time afterwards.
- `set.rs` turns words into painted lines, `paper.rs` paints the whole sheet, `rail.rs` is the scroll bar, cut into chapters. They paint on a `Canvas` (`canvas.rs`): the window, or in `leaves.rs` the pages of a PDF. So a page is what was on the screen, and the breaks shown beside the words are the ones on paper.
- `outline.rs` is the list of chapters in the margin.
- `ask.rs` is the AI at work in the document: what was asked where, and its answer taking the passage's place while it comes. `note.rs` draws the notes beside the paper.
- `desk.rs` is the top of the window, the buttons above a selection, and the menus. `look.rs` holds every colour, size and gap. `words.rs` holds everything iceoff says, in each language.
- `ledger/` is the window of a workbook. `cells.rs` is what a person works on: what is chosen, what is typed, what each key and the mouse do. `plan.rs` knows where rows and columns are, `paint.rs` paints them, `names.rs` offers functions by what they are called, `keep.rs` keeps the workbook as an Excel file. `frame.rs` holds what both kinds of window have around them, and `asking.rs` the card in which the AI is asked in both. `sieve.rs` is what a filter offers and understands, `mark.rs` what can be marked; `figure.rs` paints charts and pictures, and `draw.rs` finds the charts a table is good for. `leaf.rs` cuts sheets into pages, `print.rs` shows them before they are printed. `wish.rs` asks the AI about a workbook. It answers in lines that iceoff carries out (`crates/ai/src/table.rs`): what to say, and what to put where. Every number in them is a formula that iceoff reckons itself, on a copy first; what does not work goes back to the AI once. `askbar.rs` is the card in which that is asked and answered.
- `deck/` is the window of a presentation. `podium.rs` is the bar and the menus, `stage.rs` what a person works on and all that can be done to it, `typing.rs` writing on the page itself, `drawn.rs` pages that are drawn from their points and written in all the same, `scene.rs` what is where on it, what lines up and where there is room, `sheet.rs` the page with frames and grips, `strip.rs` all pages in small. `paint.rs` draws a page, `text.rs` its words, `bend.rs` words on a curve, `turned.rs` and `raster.rs` what the graphics card cannot do by itself, kept in the pots of `pots.rs`. `leaf.rs` makes pages for paper, `print.rs` shows them first: a page a sheet, four of them, or each with what is said. `notes.rs` is where that is written, under the page. `moving.rs` decides in what order the parts of a page come. `wish.rs` asks the AI for pages: only words go out and come back (`crates/ai/src/talk.rs`), so any presentation can be asked about and none loses its looks. `askbar.rs` is the line in which that is done, and what is said of pages nobody has looked at yet.
- `deck/show/` is a presentation being shown. `mod.rs` starts it and gets the next page ready before it is asked for, `play.rs` moves one page into the next, `hall.rs` is what everybody sees, `speaker.rs` what only the speaker sees. Both windows follow one `Show`, so it does not matter in which one a key is pressed.
- `keep.rs` keeps an Excel or PowerPoint file on disk while it is worked on: written a moment after each change, with a copy of how it was before.
- `press.rs` is the card that asks how something is to be printed, the same for every kind of file.
- `shelf.rs` knows all documents and gives each a window. `store.rs` keeps one on disk, in the person's own documents folder, under its title. `clip.rs` is the clipboard; `photo.rs` makes a picture of a chart for it, painted on the same `Canvas`, and iceoff itself still knows the chart behind that picture. On Linux with X11 GPUI hands no pictures to other programs.

- `arrive.rs` is the small window that installs and removes, `renew.rs` hears of a new iceoff and lets it take over.

A new iceoff takes over in this order: everything is written, the new one is put beside the old one and into its place, it opens the same documents, and only when its windows are there does the old one go. If they do not come, the old one is put back and says why. Every step is in `install.log`, in iceoff's own folder. The workflow “Try installing” does all of it on a real Windows, a real Mac and Linux, with the mouse (`pack/try`).

What the AI writes is wet ink (`crates/doc/src/wet.rs`): each piece it changed knows what stood there before, so a person can turn any of them back, or let all of it dry. What it took out stands there struck through until the person is content, so nothing disappears unseen. A file keeps both, so closing the window decides nothing.

A change always goes through `Editor::replace` in `crates/doc/src/editor.rs`. That is what makes undo complete: there is no other way to touch a block.

Moving a chapter counts the numbers in the headings again, and with them the mentions of a chapter in the text (`crates/doc/src/count.rs`). Those changes are wet ink too, so a person sees every place that changed.
