# Books, passwords and backups

**Books.** Completely separate sets of finances, one file each, with a folder beside it for its
receipts once it has any (`Home Receipts` for `Home.json`). The switcher (first in the
sidebar; in the toolbar when the sidebar is hidden) shows the open book's tile and name and lists
every book with its net worth, a tick on the open one, a line adding them up (when they share a
currency: the same code, never just the same symbol), then New book…, Import a Money file…, Manage books… (also under File). Switching
saves the open book first. New book: a name, one of six colours, one of six icons (the book
to start with), an optional password, and always an empty book (standard categories and
scenarios, nothing from other books). **Import a Money file** (the switcher, the File
menu, the first-launch screen) is a flow of its own: the system's Open dialog, the file
read as soon as it is chosen, then one preview (the book's tile in the file's own colour
and icon, the name it will get, what the file holds) and one Import button. The preview says
how many receipts the file lists and how many of their files were found; the new book gets its
own copies, and a missing one stops nothing. Nothing is
asked about the book: its name is the file's name (numbered, "Home 2", when a book has it,
and the preview says so), its colour and icon come from inside the file. An encrypted file
asks for its password before its contents are shown (its tile and name are known before).
Rename renames the file and the receipts folder. Delete lists what goes (with how many
receipts) and what stays, Cancel is the
default, and moves both to the Trash; the next book opens, or the first-launch screen when
none is left. The book's colour identifies its tile and single-series charts and never
stands for good or bad. Sidebar selection and navigation use the same blue across books.
The book's icon (book, house,
briefcase, piggy bank, sprout, star; any with any colour) is drawn on its tile wherever the
book is shown: the switcher and its list, Settings, the dialogs, the welcome and first-launch
screens, the lock screen. It is chosen under the colour in New book, on first launch and in
Settings, from a row that shows the six in the book's colour. On first launch the
illustration previews both choices while the person is making the book.

**A book with a password.** Optional, one per book, set when the book is made (typed twice)
or in Settings (Set / Change / Remove password). Its file is then encrypted; every save
encrypts it again. Opened without its key it shows the “Unlock book” screen (name, colour, icon, "Locked",
the password field, Unlock on Return) and nothing of it is in memory. After a successful
unlock it stays unlocked on this Mac for a set time that survives quitting (this Mac's
setting in Settings: every time the app opens, 15 minutes, 1 hour, 4 hours, 12 hours by
default, 1 day, 1 week). Each timed book counts from its last input, independently
across switches and relaunch. A change of duration applies immediately to live books.
Every-launch has no countdown. Mac lock and sleep revoke all remembered unlocks
while Money is running. The switcher and Settings say "Protected" until the app
knows whether it will ask, and "Locked" after a confirmed lock. Neither shows a balance.
A book that has shown its lock screen opens only with its password or a fingerprint, also
after quitting or an update.
Straight after the password the app offers Touch ID, **once per book per Mac whatever is
answered and whether or not turning it on worked, and never again**; Settings has an
"Unlock with Touch ID" switch for a book with a password. Turning it on (the offer's "Use
Touch ID", or the switch) asks for a fingerprint first, and says once, above every screen,
why if it stays off. With it on, a fingerprint opens the book in place of the password,
when the time is up and after "Lock now" (File menu, the switcher, Settings), which locks
at once and leaves Touch ID as it is. **Opening the app on a locked book that a fingerprint
opens asks for the fingerprint at once, without a press** (the owner's call, December 2026);
a book locked while the app is open waits for its button. It stays on through a change of password and goes
with the password or the book. A book whose latest changes couldn't be saved, or whose file has been moved away,
isn't locked: it stays open and says why. A wrong password is said under the
field; a damaged file gets the corrupt-file rule. Changing the password warns that older
copies keep the old one; an export is encrypted the same; an encrypted file being imported
asks for its password before its preview and keeps it (under a key of its own). A locked
book shows "Locked", on its own tile (its colour and icon are readable in its file), in the
switcher and in Settings (where it can be opened, to its lock
screen) and isn't counted in the line adding books up. "A forgotten password cannot be
recovered" is said where a password is set (New book, first launch, the password dialogs),
on the lock screen, and behind the "i" of Settings' Password line. No hint.

**Receipts and a password.** Setting, changing or removing a password covers the book's receipts.
If one can't be read the password isn't set and the reason is given; one that is missing is said, and is
encrypted if it comes back. A readable file in
the folder that no bill lists goes too: back to its bill when it is a receipt that was missing, into
the history (encrypted) where there are backups, or for good. Export a copy says when an earlier
copy's readable receipts are still beside an encrypted one.

**Backups.** (The owner's calls, December 2026; the design is Astra's, windows 01–12.)
**The history on this Mac** is always on, for every book, with no switch: before a save
replaces a book's file, the version it replaces is kept (the day's first change keeps the
day's version; a later save that day keeps nothing more; opening, reading, a failed save
or a save that changes nothing keep nothing; a change of password is a replacement too).
A copy is an ordinary Money file, encrypted exactly as the book was that day, or readable.
Copies younger than 30 days are kept as Daily; older, the latest of each of twelve months
as Monthly; the rest go. A deleted book's copies stay, as they were labelled on the day it
was deleted, until 60 days after, then go. A copy's receipts are kept beside the copies, each file once, until no backup
made by the day it was removed is left. **The extra folder** (one for this Mac, off
until chosen; Google Drive's or iCloud Drive's folder, Dropbox, a disk) gets a copy of
every backup made after it was chosen, of every book, as `<Book>/<when>/<Book>.json`,
and each receipt once as `<Book>/Receipts/…`,
never replacing a file there; a folder that isn't there never holds a save up (the copy
waits for Try again or the next backup). Choosing one shows what will happen first (who
can read the copies, that only files are written); Books and the history itself can't
be chosen, nor a folder that can't be written. Stop leaves both sets of files where they
are. **The Backups page** (Settings › This Mac › Backups › Manage backups, or This book ›
Backups › View backups; under Settings, which stays selected, with "‹ Settings" back):
where backups go; the history by book or deleted book (a list of each with its tile),
each copy's date, time, Kept as, Encrypted or Readable (from the file itself), size, and
Restore; a deleted book says when it was deleted and until when its copies stay.
**Restore** opens the import preview on the copy: an encrypted one asks for the password
the book had that day (even when the book is open with Touch ID), then shows what it
holds; Import makes a new book ("Home 2"), and neither the book nor the copy changes.
**Setting a password** with readable copies left on this Mac asks "Remove {n} readable
backups?" (and how many readable receipts are kept with them, which go too) (Keep backups the default, Return and Escape; Remove only by a deliberate
press), naming the extra folders whose copies stay readable. If Money cannot check the
history, Check again recounts before offering removal. A pending decision is remembered
on this Mac by book name and salt, then checked again after unlocking. **Deleting a book** says
how many of its copies stay and until when. **With no book left** the first-launch screen
offers "Restore a backup" beside "Import a Money file" while a deleted book's copies
remain, with the date they go.

**A book from a newer Money** opens to look at: a line above every screen says so, with
"Export a copy" of the file as it is; nothing can be changed and nothing is written. One
this build can't read at all shows "Open this book in a newer Money to see all its data."
with the same copy. Neither is ever set aside. **A second copy of the app** says "Money is
already open" and quits.

**Privacy mode** (`View › Hide Amounts`, `⇧⌘H`) stays on across book switches, on the lock
screen, and on first launch until explicitly turned off. While it is on, the book switcher's
net worths and combined total and import/restore previews' net worths are masked.
