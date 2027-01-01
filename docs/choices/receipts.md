# Receipts on bills (issue #59)

The first thing Money keeps beside a book's file, so this was written before the code. The two
failures it is designed against: losing a receipt, and leaving a readable one behind in a book
with a password. The file format is in [ENCRYPTION.md](../../src/books/ENCRYPTION.md).

## Where a file lives

- **One folder per book**, `Books/<Book> Receipts/`, made when the first file is attached. The
  book's name gives the folder's name and nothing in the book repeats it, so a copy of a book
  made in Finder never points at the first book's folder. Books are listed from `.json` files
  only, so a folder is never one.
- **A name is free only when both are**: making, importing or renaming a book refuses a name (or
  numbers on) when a folder of that name already holds anything. Two books' files never mix. An
  empty folder is in nobody's way.
- **Nothing is followed through a link.** A link in the folder's place counts as no folder, and
  attaching then says so.
- **A file is written once and never changed**, as `<32 hex digits>.<pdf|png|jpg|heic>`, or
  `.enc` when encrypted. The digits are random. The person's own file name is only in the book.
  A name in a hand-edited book that isn't of that shape is never joined to a path.

## What the book keeps

`Bill::files`, left out when empty: `id`, `name`, `kind`, `size`, `added`, `sha256` (of the file as
it was added), `file` (the random digits) and, in a book with a password, `key` (a random 32-byte
key for that one file). `LEVEL` stays 3: nothing has been released since splits raised it.

Keys in the book's own record mean that a changed password rewrites no file, that an old backup
with an old password opens exactly the files that backup listed, and that each file's key is as
safe as the book is.

## Order of writes

1. **Adding.** Read into memory (type from its content, at most 25 MB), written under a new name,
   synced, read back (decrypted and checked), **then** the bill is changed and the book saved. If a
   file can't be written the bill stays in the form with the reason, and what was written of that
   attempt goes.
2. **Removing.** The book is saved without the entry, **then** the file leaves the folder. The
   store compares what the book on disk listed before a save with what it lists after, so every way
   a bill can go is covered by one rule.
3. A crash between the two steps leaves a file no book lists. That is harmless: it is counted in
   the log, without its name, and left alone.

## Setting and removing a password

Every file is written again in its new form under a new name; the book is saved with the new
names and keys in one exchange; then the old files go. **Before the first new file is written** their
names, chosen first, are in a note in the folder, `.changing.json`, with which way the change goes. (Written
after them, as the first version did, a crash while a password was being removed left readable
copies nobody knew of.) Before the exchange it is written again with exactly what replaces what.

| Crash | What is there | At the next start |
| --- | --- | --- |
| before the note | the old book and every old file | nothing to do |
| while the new files are written, or before the exchange | the same, some new files, and the note | the book is still in its old form: the **new** files go |
| after the exchange | the new book and every new file, and the old files | the book is in its new form: the **old** files go |

Whether the exchange happened is read from the book's file (encrypted or not), which needs no
password, so readable leftovers go at the next start even while the book is locked. Old files that
can't be removed are said at once and tried again at the next start.

- A file that is **missing** keeps its entry as it was. If it comes back in a book with a password
  it is readable, so Money encrypts it then, in the same way, by itself.
- A file that is there and **can't be read** stops the change, with nothing changed: Money can't
  promise a protected book with a readable file in its folder.
- A **damaged** file is carried over byte for byte where its bytes can be had (it still reads as
  damaged). One that no longer decrypts keeps its entry and its file.
- Changing a password rewrites no file.

## Backups

- **The history on this Mac** keeps files once, in `Backups/<Book>/Receipts/`, as hard links where
  the volume allows and copies where not. They go in when a backup that lists them is kept. A
  file's name there gains `.removed-<when>` once the book no longer lists it.
- **How long.** A removed file goes when no kept backup was made at or before its removal. That
  needs only the backups' dates, so it works for encrypted ones Money can't read. It can keep a file a
  little longer than a backup listing it, never shorter. If the clock was set back, the newest
  backup's time is used as the removal's.
- **A removed file leaves the book's folder only once the history holds it** (or there is no
  backup at all). When that fails it stays where it is, unlisted.
- A problem keeping receipts is logged and never fails a save.
- **A deleted book**: every file in its folder is held first, then frozen with its backups for 60
  days and removed with them.
- **The extra folder** gets each file once, in `<Book>/Receipts/`, through the same waiting list as
  copies. What is already there is recorded per chosen folder. A file there whose bytes are wrong is
  never replaced; the right one goes beside it as `… 2`.
- **Remove readable backups?** counts readable receipt files too and removes them with the copies.

## A book's other trips

- **Rename** leaves a note (`Books/.renaming.json`) while the two names change, so a crash between
  them is finished at the next start. If the folder can't be renamed the file's name goes back.
- **Delete** moves the folder to the Trash first, then the file. If the folder can't go, nothing
  has changed; if the file then can't, the folder is put back.
- **Import and Restore** look for each file beside the source, in the history or extra folder it
  came from, then in any receipts folder on this Mac by its random name. The checksum decides,
  so the wrong file can't be taken. The new book gets copies of its own under new names
  and keys. What isn't found keeps its entry. This is also what makes the copy saved when a book
  can't be saved ("Save a copy and quit") find its receipts again: that copy is written while the
  book's own disk may hang, so it holds the book alone.
- **Export a copy** puts the files as they are in `<Copy> Receipts` beside it, adding to a folder that
  is there and replacing nothing.

## Missing files

The book never depends on them. Whether each listed file is there is looked at when a book opens,
when the Receipts tab opens, when the window gets the focus again and after an attach: that is what
makes files put back in Finder show again by themselves. Nothing repeats on a timer. "Not found",
"damaged" and "can't be read" are told apart, and all three from a bill that never had a receipt.

## Drawing

- **Nothing drawn is ever written to disk.** Money uses Rune's bounded decoder
  (`raster_rgba_contain`), which has no cache, rather than `ImageCache`. Files are read on the
  store's thread and decoded on one of Money's own, at the size shown. Small previews are
  kept for about the last 48, the open file alone at full size. All of it goes with the book's other
  state when it locks, closes or is switched, and an answer that arrives later is dropped.
- **Limits**: 120 million pixels in, 3,000 pixels a side out.
- PDF pages are `rune::PdfPreview` (CoreGraphics). HEIC stills are ImageIO, in `receipts/heic.rs`:
  the crate's second module with `unsafe`. Neither exists on Linux, so both sit behind
  `receipts::draw::System`, which tests and scenes replace.

## In the app

- **Files wait in memory until Save.** Nothing is written for a form that is cancelled.
- **Attaching from the Receipts tab is saved at once**, since there is no form open to save.
- **The viewer takes the form's place** while it is open and gives it back, rather than stacking a
  dialog on a dialog. From the form, renaming and removing wait for Save like the rest of it; from
  the tab they are saved, and removing asks first.
- **Receipts takes the page**, as Flow does: the figures and charts above the tabs step aside, or
  the previews would start below the window.
- **All years** is `Choice::All(span)`, from the first bill to the last, kept up as bills change. It
  has nothing to compare.
- **A split bill under a category filter** counts its part, in the totals, in the exported list
  and in the exported file's name.
- **A name's ending follows what the file is**, so a PNG called `x.pdf` becomes `x.png`.
