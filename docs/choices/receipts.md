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
3. A crash between the two steps leaves a file no book lists. In a book without a password that is
   harmless: it is counted in the log, without its name, and left alone. In a book with one it
   must not stay readable: setting the password takes it along (below), and so does the next look
   at the folder.

**Not knowing never counts as "no".** A book file, a folder or a receipt Money can't look at may be
protected, may hold a readable file, may be the only copy. What the book on disk lists is taken
from the bytes being replaced, or from opening it, and is forgotten when another file is opened in
its place. Without it nothing is removed from a folder and nothing in the history is marked.

## Setting and removing a password

Every file is written again in its new form under a new name; the book is saved with the new
names and keys in one exchange; then the old files go. **Before the first new file is written** their
names, chosen first, are in a note in the folder, `.changing.json`. (Written after them, as the
first version did, a crash while a password was being removed left readable copies nobody knew of.)
Just before the exchange it is written again with exactly what replaces what, and **the SHA-256 of
the book's file before and after**.

| Crash | What is there | At the next start |
| --- | --- | --- |
| before the note | the old book and every old file | nothing to do |
| while the new files are written | the same, some new files, and the note, which names no new book | no book ever listed them: the **new** files go |
| before the exchange | the old book, every old and new file, and the note | the book's file is the one from before: the **new** files go |
| after the exchange | the new book and every new file, and the old files | the book's file is the new one: the **old** files go |
| after the exchange, and the book was saved again (the old files couldn't be removed at first) | the same, with a book file the note doesn't know | a readable book says what it lists. One with a password says so once it is opened: until then nothing goes |
| any, and another file is put in the book's place | a book file the note doesn't know | the same |

Which book is on disk is told from its file's SHA-256, which needs no password, so readable
leftovers go at the next start even while the book is locked. (Whether it is encrypted, which the
first version went by, doesn't tell when a readable file is encrypted in a book that has a password
already: the book is encrypted before and after, and the wrong files went.) The same rule decides
after a save that failed, since the exchange can have happened all the same. What one change couldn't take away is
in the note of the next, and stays there if that one fails. Old files that
can't be removed are said at once and tried again at every save, when the book opens and at the next start.

- A **readable file no bill lists** (Money stopped between writing it and saving the book) goes
  with the old ones when a password is set, and when one turns up later in a book with a password.
  The history takes it first, like any removed file, where there is one.
- A file that is **missing** keeps its entry as it was. If it comes back in a book with a password
  it is readable, so Money encrypts it then, in the same way, by itself.
- A file that is there and **can't be read** stops the change, with nothing changed: Money can't
  promise a protected book with a readable file in its folder.
- Encrypting a file that came back writes only the readable files again.
- A **readable file put back under a name the book doesn't know**, from a copy of the folder made
  before the password, is compared with the receipts that are missing or damaged: one with the very
  same bytes is encrypted as that receipt, and it shows again. One Money can't read stops the change,
  since it may be just that. A numbered file (`….pdf 2` from an export, `… 2.pdf` or `… copy.pdf` from Finder) gets back the name it is a copy of, which a
  backup may list (a damaged file there makes way for it), or a new one when that is taken, and is then taken like any other. So is a readable
  one put there under the name of an encrypted one. Neither history nor export takes that one as it is.
- A **damaged** file is carried over byte for byte where its bytes can be had (it still reads as
  damaged). One that no longer decrypts keeps its entry and its file.
- Changing a password rewrites no file, but for a readable one that came back.

## A readable receipt in a book with a password

It happens in one way: its file was away when the password was set, and comes back. The book, and
every backup made meanwhile, lists it as a readable file. Money encrypts it as soon as it sees it
(or once the form on screen is done with, and in any case as the book locks, another takes its
place, it is deleted or Money quits; if it can't, it says so, before quitting and deleting too: a
locked book with one in its folder isn't deleted until it has been unlocked or the file taken out), and tells the app what the book lists
now, in case the app stays in it. A save already on its way with the old names is given the new ones
(`Known::follow`), or it would read as the receipts' removal. But a backup, an export or the history may need it before or after that. So **nothing Money writes
for a book with a password is ever a readable receipt**: in the history, the extra folder and an
exported copy the file goes as its **twin**, encrypted under the same random digits with a key made
from the checksum the book keeps of it. Whoever can open a book that lists the file can open its
twin, and restoring and importing look for it under either name. (The first version held it
readable, and then either a readable file was left or a backup lost it.) One thing is older than the
password and keeps its form: a readable backup that was kept, and its receipts, still waiting for an
extra folder that is away. They go as they are, as that backup does.

## Backups

- **The history on this Mac** keeps files once, in `Backups/<Book>/Receipts/`, as hard links where
  the volume allows and copies where not. They go in when a backup that lists them is kept. A
  file's name there gains `.removed-<when>` once the book no longer lists it, and loses it if the
  book lists the file again (an older book file put back by hand).
- **How long.** A removed file goes when no kept backup was made at or before its removal. That
  needs only the backups' dates, so it works for encrypted ones Money can't read. It can keep a file a
  little longer than a backup listing it, never shorter. If the clock was set back, the newest
  backup's time is used as the removal's. While any backup's folder can't be read, nothing goes.
- **A removed file leaves the book's folder only once the history holds it**, the same file byte for
  byte: where the history has another under that name (one of the two is damaged) it goes beside it
  as `… 2`. The same is looked at as each backup is made: a receipt that isn't the history's own
  hard link any more is compared, and made one again if it is the same. (On a volume without links
the history's copy gets the file's date, and is compared when either has another.) When that fails it stays where it is, unlisted. Two cases need nothing held: there is no
  backup at all, or the file was written in this session and no backup was kept since. Every other
  file is held, whether or not a backup is known to have missed it, because what was known can be
  lost: the file was away that day, the catalog was rebuilt, Money was started again.
- A problem keeping receipts never fails a save: what the history couldn't take is tried again with
  every backup, and before the file leaves the book's folder.
- **Remove readable backups?** turns a readable receipt into its twin while any backup is left,
  since an encrypted one may list it. A readable backup that can't be removed keeps its receipts,
  and both are said. If the history can't be read the question stays open.
- A first backup cut short by a crash leaves receipts in a history folder without a copy, which is no
  book's. The next start removes those a book still has in its own folder, and leaves the rest: the
  backups may have been moved away by hand, and these be the only ones.
- A file the history takes late, as it leaves the book's folder, waits for the extra folder too, when
  a copy there lists it or is encrypted and can't say. One removed while the history couldn't take
  it, and left in the book's folder as Money quit, is taken right after the next backup is made. While
  any copy is encrypted the history takes files as twins, also once the password is gone.
- A duplicate (`… copy.pdf`) is given to the history under the name it is a copy of before the book is
  protected or deleted: the file by that name can be gone or damaged, and backups list it. If the
  history can't take one, the others are still given to it; the book isn't protected, and that is
  said. Removing a password leaves duplicates as they are.
- **Before a removed file goes for good** the readable copies left are asked whether they list it
  after all. A receipt the book lists and has lost stays, encrypted, when readable backups are removed.
- **A deleted book**: every file in its folder is held first (one that can't be is said in the log,
  and is in the Trash with the book), then frozen with its backups for 60
  days and removed with them.
- **The extra folder** gets each file once, in `<Book>/Receipts/`, through the same waiting list as
  copies. What is already there is recorded per chosen folder. A file there whose bytes are wrong is
  never replaced; the right one goes beside it as `… 2`. Where the history has two files under one name both go. **With every copy Money looks whether the
  receipts it lists are there**, by name and size, and sends those that aren't: the folder can be
  another disk of the same name, or someone may have tidied it.
- **Remove readable backups?** counts readable receipt files too.

## A book's other trips

- **Rename** leaves a note (`Books/.renaming.json`) while the two names change, so a crash between
  them is finished at the next start. If the folder can't be renamed the file's name goes back.
  Files still being attached as a book is renamed go to its new folder; a deleted book takes none.
- **Delete** moves the file to the Trash first, then the folder. If the folder can't go the file is
  put back. A crash between the two leaves the folder in Books without its book, which loses nothing:
  put the file back and they are together again. (The other way round, as at first, it left a book
  whose receipts were in the Trash.)
- **Import and Restore** look for each file beside the source, in the history or extra folder it
  came from, then in any receipts folder on this Mac by its random name. The checksum decides,
  so the wrong file can't be taken. The new book gets copies of its own under new names
  and keys. What isn't found keeps its entry. This is also what makes the copy saved when a book
  can't be saved ("Save a copy and quit") find its receipts again: that copy is written while the
  book's own disk may hang, so it holds the book alone.
- **Export a copy** puts the files as they are (a readable one of a protected book as its twin) in `<Copy> Receipts` beside it, adding to a folder that
  is there and replacing nothing (another file under a receipt's name stays, and it goes beside it as
  `… 2`). An encrypted copy written over a readable one leaves that one's readable receipts beside it:
  Money says how many, since it removes nothing there.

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
- **Limits**: 120 million pixels in, 3,000 pixels a side out. A HEIC file's size is read from its
  `ispe` boxes before ImageIO is asked for anything.
- PDF pages are `rune::PdfPreview` (CoreGraphics). HEIC stills are ImageIO, in `receipts/heic.rs`:
  the crate's second module with `unsafe`. Neither exists on Linux, so both sit behind
  `receipts::draw::System`, which tests and scenes replace.

## Left as they are

Small gaps, known and accepted:

- **A receipt can go from the history too early** when all of this happens: it was removed, an older
  book file that lists it is put back by hand without the receipt's own file, the history can't be
  written as the next backup is made, and the backups that list it are encrypted. Money then can't
  note that the receipt is listed again, and can't ask those backups before it goes. Readable
  backups are asked.
- A readable backup that was kept, and its receipts, still waiting for an extra folder that is away
  when a password is set, go there as they are.
- A receipt removed while the history couldn't take it, and left as Money quit, stays in the book's folder
  and in the history after its backups have gone. No bill shows it.
- A duplicate (`… copy.pdf`) taken as a password is being set goes to an extra folder as it is, when a
  readable backup there lists it.
- A book renamed in the moment its copy is going to the extra folder: what was found missing there is
  found again with the next backup.
- A backup made with the clock set back to before the extra folder was chosen goes there, but a receipt
  of its that the history takes late doesn't. Backups made before the folder was chosen look just the
  same, and their receipts have no place there.
- An outside program that overwrites a receipt in place changes the history's copy with it, where the
  two are one file (a hard link).

Older than receipts, and true of them now too, since they follow the book's copies. All are about
"Remove readable backups?" missing a readable copy, which goes when its time is up:

- the catalog is lost straight after a book was renamed;
- Money stops between setting a password and asking the question;
- a book is deleted, put back from the Trash and then given a password (its earlier history counts as
  a deleted book's for 60 days);
- the catalog can't be read while a new book has a deleted one's name.

## In the app

- **Files wait in memory until Save.** Nothing is written for a form that is cancelled.
- **Attaching from the Receipts tab is saved at once**, since there is no form open to save.
- **The lock screen names no file**, and a dialog of the system's left open over a locked book holds
  neither a receipt nor its key.
- **What is being attached arrives before anything changes the book.** Opening another book waits
  for it, and so does locking; renaming, deleting and a password can be asked again a moment later. A
  form open on the same bill gets the file too.
- **A receipt that isn't saved yet isn't a removed one.** Encrypting a returned receipt as the book is
  left saves the book as it is on disk; what the app has and couldn't save stays in the folder.
- **Quitting during a Save** waits for its receipts. If they can't be written Money stays open, with
  the form and why. A book that has to lock can't stay: the bill is saved as typed without them, and
  that is said.
- **Renaming and removing in the viewer are about the file they were asked of**: the others can't be
  turned to until it is done or cancelled.
- **Eight previews at a time** are read and drawn. A long list scrolled past asks only for what is
  still on screen.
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
