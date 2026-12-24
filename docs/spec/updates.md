# Updating Money

Money updates itself from its GitHub releases (`hbswift/money`). The design and the wording were
approved by the owner on 23 December 2026. Making a release is in [build](../build.md); why it
works this way is in [decisions](../decisions.md).

**What goes out, and when.** One check on every launch, and nothing by itself after that. Every
other check is a press: the sidebar button, Settings, or Money › Check for Updates…. A check
reads one small file about the newest release and downloads nothing. A download starts only from
a press, for the release that was on screen: Money asks the feed again first, and if another
release has taken its place it shows that one and downloads nothing. Requests say
`Money/<version>` and nothing about the person, the Mac or the books.

**What is trusted.** Only what the owner's key signed. A missing or wrong signature, a different
file or size, or a release older than one already seen is refused. The notes aren't covered by
the signature: they are shown as plain text, cut to fixed limits, and links go only to this
project's own release pages. Nor is the download's address, so only the exact one of that
version's ZIP is ever asked for.

**The button beside Settings** is there whenever the sidebar is, 32 points, and its look is what
pressing it does:

| State | Button | Its help and accessible name |
| --- | --- | --- |
| Never checked | muted refresh | Check for updates |
| Checking | turning refresh, unavailable | Checking for updates… |
| Up to date | muted refresh | Money 0.1.0 is the latest version. Click to check again. |
| Available | blue, download arrow with a dot | Update 0.2.0 ready to download (60 MB). |
| Downloading | arrow in a ring that fills, unavailable | Downloading update (42%) |
| Verifying | turning blue refresh, unavailable | Verifying Money 0.2.0… |
| Ready | blue, restart arrow with a tick | Update 0.2.0 downloaded. Click to restart and install. |
| Offline at launch | muted refresh | Check for updates. Money couldn’t reach GitHub. |
| No update information at launch | muted refresh | Check for updates. GitHub didn’t have the update information. |
| A check that got no answer | muted refresh | Couldn’t check for updates. Click to retry. |
| A check that got no update information | muted refresh | GitHub didn’t have the update information. Click to retry. |
| Interrupted | as Available | Download failed for 0.2.0. Click to retry. |
| Rejected | muted refresh | Invalid signature. Click to check again. |
| Wrong location | muted refresh | Move Money to Applications. Click for instructions. |
| Moved or replaced | muted refresh | Money was moved or replaced. Click for instructions. |
| Not writable | as Available, or as Ready once downloaded | Install failed for 0.2.0. Click to retry. |
| Didn't install | as Available | Update 0.2.0 didn’t install. Click to download again. |

**The release card** opens over the button on hover or keyboard focus when the release has
notes: the state, `0.2.0 · 3h ago · 60 MB`, then "What’s changed" in that release and a link to its
page. Versions the person skipped aren't listed (the owner's call). It stays while the pointer crosses to
it (150 ms). Tab goes from the button into the notes and Shift-Tab back; Escape closes only the
card. Opening it asks for nothing.

**Settings › This Mac › Version** has the version running, a line and one button:

| State | Line | Button |
| --- | --- | --- |
| Never checked | Not checked yet. | Check for updates |
| Checking | Checking for updates… | Checking |
| Up to date | You have the latest version. | Up to date (still checks) |
| Available | 0.2.0 available · 60 MB | Download |
| Downloading | 0.2.0 · 42% of 60 MB | Downloading |
| Verifying | Verifying Money 0.2.0… | Verifying |
| Ready | 0.2.0 is ready to install. | Install |
| Offline at launch | Last check couldn’t reach GitHub. | Check for updates |
| No update information at launch | Last check found no update information. | Check for updates |
| A check that got no answer | Couldn’t reach GitHub. Check your internet connection. | Try again |
| A check that got no update information | GitHub didn’t have the update information. | Try again |
| Interrupted | Download interrupted. Try again. | Retry download |
| Rejected | Invalid signature. Nothing was installed. | Check again |
| Wrong location | Move Money to Applications first. | How to update |
| Moved or replaced | Quit Money and open it again first. | How to update |
| Not writable | Check permissions for Money in Applications. | Retry download, or Retry install once downloaded |
| Didn't install | 0.2.0 didn’t install. | Retry download |

**Money › Check for Updates…** (after About Money) answers in a dialog, with no book open and over
an open form too. The dialog follows what happens: "Checking for updates…", "Money is up to date",
"Money 0.2.0 is available" (Later, Download), "Downloading Money 0.2.0", and, left open, the
restart question. Closing it stops nothing. A verified download isn't checked again: the menu
shows the question.

**Results appear where they were asked for.** A download started from the sidebar, or from a
dialog since closed, ends in a line under the toolbar: "Money 0.2.0 downloaded." (Review update)
or the failure's title (Show details). One started in Settings, with Settings still open, ends in
its own line. A launch check that fails or finds nothing says nothing, aloud either. The line waits behind a book's own notice and
isn't on a lock screen.

**Restarting.** "Install update 0.2.0 and restart Money?" (Later, Restart and install). The words
under it are for what is on screen:

- a book: "Money will save your changes, quit and reopen. Finish or cancel any open edits first."
- no book yet: "Money will quit and reopen. You’ll return to this screen."
- a locked book: "Money will quit and reopen. This book will stay locked."
- a newer Money's book: "Money will quit and reopen. This book won’t be changed."

Only this button installs. Quitting, closing the window and Save a copy never do.

- **Something typed comes first.** With a form open, a first book half named or a password typed,
  "Finish your edit first" has one button, back to where it was typed. The failures' Quit Money
  waits for it too.
- **Then the checks quitting makes.** If the save can't be confirmed, "Money couldn’t confirm the
  save" is the same dialog as at quit. Retry goes on with the restart, Cancel quit stays, and Save
  a copy quits: "Quitting this way won’t install the update."
- **Then the window is covered**: "Installing Money 0.2.0…", "Money will reopen when the update is
  installed." Money quits, a helper swaps the app in one step and opens it. If the new copy
  doesn't start, the old one is put back and opened. One case isn't caught: a copy that macOS had to
  open the second way and that then hangs before it draws ([mac.rs](../../src/updates/mac.rs)).
- **The next launch says how it went**: "Money was updated to 0.2.0.", or the update as one that
  didn't install.

**Failures**, as the dialog has them:

| Title | Words | Buttons |
| --- | --- | --- |
| Couldn’t check for updates | Money couldn’t reach GitHub. Check your internet connection and try again. | Cancel, Try again |
| Couldn’t check for updates | GitHub didn’t have the update information. Try again later. | Cancel, Try again |
| Download interrupted | The download stopped before it finished. Try downloading Money 0.2.0 again. | Cancel, Retry download |
| Money couldn’t verify the update | The signature for Money 0.2.0 was invalid. Nothing was installed. Check again for a new download. | Cancel, Check again |
| Move Money to Applications | Quit Money, move it to the Applications folder, then open it there and check again. | Stay open, Quit Money |
| Money was moved or replaced while it was open | The copy that’s running isn’t in its folder any more. Nothing was installed. Quit Money, then open it again. | Stay open, Quit Money |
| Money couldn’t install the update | You don’t have permission to replace Money in Applications. Check the folder permissions, then try again. | Cancel, Retry install |
| The update didn’t install | You’re still using Money 0.1.0. Download 0.2.0 again to retry. | Cancel, Retry download |

The second is for a check GitHub answered with an error (there is no release yet, or it has no
`latest.json`) or with something that isn't one. An answer that is cut off counts as none.

Whether Money can be replaced where it is gets checked before a download, so nothing is fetched in
vain, and again before the restart. Retry install asks the restart question again. If another
version is in Money's place by then, or Money was moved, nothing is downloaded or installed. A download that stalls is given up after 15 minutes.
