# Money: QA checklist for a Mac

A script for an LLM computer-use agent (or a patient person) to test a build of Money on a
real Mac and report what is wrong. It covers every screen and feature in
the [product spec](docs/spec/), and first of all the things that have never been
seen on a Mac (marked `[mac]`; [TODO.md](TODO.md) lists them). Section 7 says what it
leaves out.

You are the tester. Read sections 1 to 4 before touching the app, then work through
section 5 in order and finish with section 6. The whole list is 242 checks and takes
several hours; the 41 marked `[smoke]` make a short pass (section 5 says how).

## 1. Rules

1. **Never open the owner's real books.** Every launch in this document passes
   `MONEY_DATA_DIR`, which points Money at a folder under `~/MoneyQA`. Check S-03 proves it
   took effect. If Money ever shows a book you did not create, or Settings › All books shows
   a folder outside `~/MoneyQA`, quit Money at once (⌘Q), change nothing, and report it as
   the run's first failure.
2. **Test, don't fix.** Never edit the app, its bundle or its source. Don't work around a
   failure to make a later check pass; record it and move on.
3. **One check, one result:**
   - `pass`: everything under *Expect* held.
   - `fail`: any part of *Expect* did not hold, or the app crashed, froze for more than
     10 seconds, or showed an error the check doesn't expect. Repeat the check once from
     its first step to see whether it fails again, and say which in the report.
   - `blocked`: the check could not be carried out for a reason outside the app (no Touch
     ID sensor, no internet, it needs a fingerprint or the Mac's login password, an earlier
     failure left the app without what this check needs). Say why.
   - `skipped`: you chose not to run it (out of time, not in the pass you were asked for).
4. **A failure never ends the run.** If it leaves the app in a state later checks can't use,
   get back to a usable state the shortest way (cancel the dialog, quit and reopen, at worst
   recreate the data from section 4) and say so in the report.
5. **Quoted text is what the app shows.** `"Update balances"` is a label to find on screen.
   Apostrophes may be typographic (’) and a trailing "…" is one character: menu bar items
   and rows of a menu that ask for more end in it, buttons in the window never do. If the behaviour
   is right and only the wording differs from this document, the check passes and the
   difference goes under `observations`: this document may be the stale one.
6. **Amounts are exact.** Where a figure is given, the screen must show that figure. Money
   writes a negative with a real minus sign (−, U+2212) and headline figures in whole units
   (`$126,901` for $126,900.50); a check says which it means. Dates on screen read
   `Jan 15, 2026`.
7. **Evidence.** Take a screenshot for every failure and save it as
   `~/MoneyQA/shots/<check id>.png`. After a failure that involves files, saving, the
   Keychain, Touch ID, the Trash or prices, copy the last 40 lines of the log
   (`money_log`, below) into the report.
8. **What you must not do:** type the Mac's login password or an Apple ID anywhere; turn
   off Wi-Fi or the network; change System Settings other than Appearance in check T-10
   (put it back); empty the Trash; delete or move anything outside `~/MoneyQA` except
   through Money's own "Move … to Trash" and the preferences file S-01 moves aside (section
   6 puts it back). If macOS asks for the login password (the Keychain may, see N-09),
   click Deny or Cancel and record what happened next.
9. **Things you may see that are not failures:** the first open of an unsigned build being
   refused by macOS (S-02 deals with it); a Keychain prompt naming Money after a new build
   was installed; the Dock icon bouncing for a second copy before its alert.
10. Anything that looks wrong and no check covers (a clipped label, a figure that doesn't
    add up, a slow screen, a typo) goes under `observations` with a screenshot. It doesn't
    change the counts.
11. Record the state of System Settings › Keyboard › Keyboard navigation. Check L-02,
    R-04 and R-07 with the owner’s setting. Ask the person at the Mac to repeat them with
    the other setting and restore the original. Record which keys reached the app. If an
    automation tool misses typing, Tab or Escape, try the physical key before attributing
    the result to Money. Record a tool limitation as blocked if no one can verify it.
12. Keep each run’s report and screenshots separate. Record substitutions and repeats
    under the original check ID. Start a fresh disposable book whenever a check depends on
    the absence or contents of a daily backup. Use the drawn text for visual checks and
    the accessibility tree for spoken labels, which may include extra words or exact cents.

## 2. The report

When the run ends (or you are stopped), write `~/MoneyQA/report.json` and give the same
content as your final answer, preceded by one line:

```
RESULT: <passed> passed, <failed> failed, <blocked> blocked, <skipped> skipped, of <total> checks
```

```json
{
  "app": { "version": "0.1.0", "bundle_path": "/Applications/Money.app" },
  "mac": { "macos": "26.1", "model": "MacBook Pro (M4)", "touch_id": true, "internet": true },
  "run": {
    "started": "2026-12-14T09:00:00-05:00",
    "finished": "2026-12-14T13:40:00-05:00",
    "pass": "full",
    "sections": ["S", "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "T", "Z"]
  },
  "summary": { "total": 242, "passed": 229, "failed": 3, "blocked": 8, "skipped": 2 },
  "failures": [
    {
      "id": "M-06",
      "title": "Delete a book that isn't open",
      "severity": "data-loss | wrong-result | broken | misleading | cosmetic",
      "steps": "What you did, in order, with what you typed.",
      "expected": "What this document said would happen.",
      "actual": "What happened instead, with the exact words and figures on screen.",
      "reproducible": "always | sometimes | once",
      "evidence": ["~/MoneyQA/shots/M-06.png"],
      "log": "The log lines from around the failure, or null."
    }
  ],
  "blocked": [ { "id": "N-17", "reason": "Needs a fingerprint." } ],
  "skipped": [ { "id": "N-11", "reason": "A 16-minute wait; out of time." } ],
  "observations": [
    { "where": "Settings at the largest text size", "what": "The log path is cut off.", "evidence": ["~/MoneyQA/shots/obs-1.png"] }
  ],
  "results": { "S-01": "pass", "S-02": "pass", "M-06": "fail", "N-17": "blocked", "N-11": "skipped" }
}
```

- `results` has one entry for **every** check id in this document (242), whatever its
  outcome, and `summary` is counted from it: `total` is the number of ids, and the four
  counts add up to it. `passed` is the number of correct checks, `failed` the number of
  incorrect ones.
- `run.pass` is `full`, `smoke`, or `sections` (then `run.sections` lists the ones run);
  every check outside the pass is `skipped` with the reason "not in this pass".
- `failures` has one entry per `fail`, most serious first. Severity: `data-loss` (something
  the owner typed is gone, or a book can't be opened), `wrong-result` (a figure, date or
  list is wrong), `broken` (a feature can't be used, a crash, a hang), `misleading` (the app
  says something untrue or hides what happened), `cosmetic` (layout, clipping, colour).
- If nothing failed, `failures` is `[]` and the RESULT line still gives the counts.
- Don't soften a failure and don't inflate one: say what you saw.

## 3. Setting up

Run these in Terminal. `APP` is wherever the build under test was put; the dmg is
`Money-<version>-universal.dmg` and its `Money.app` is usually dragged to
`/Applications`.

```sh
mkdir -p ~/MoneyQA/shots ~/MoneyQA/files ~/MoneyQA/extra
cat > ~/MoneyQA/qa.sh <<'EOF'
QA="$HOME/MoneyQA"
APP="${APP:-/Applications/Money.app}"
PREFS="$HOME/Library/Application Support/local.money.app/prefs.json"
# Open Money on a QA data folder (default: data). Always a new instance, never the owner's.
money_open()  { open -n -a "$APP" --env MONEY_DATA_DIR="$QA/${1:-data}"; }
# The same without LaunchServices, if `open --env` isn't honoured on this macOS.
money_exec()  { MONEY_DATA_DIR="$QA/${1:-data}" "$APP/Contents/MacOS/money" >/dev/null 2>&1 & }
money_running() { pgrep -x money >/dev/null && echo running || echo "not running"; }
money_log()   { tail -n "${2:-40}" "$QA/${1:-data}/Logs/Money.log"; }
money_books() { ls -la "$QA/${1:-data}/Books" 2>/dev/null; }
money_backups() { find "$QA/${1:-data}/Backups" -name '*.json' 2>/dev/null | sort; }
EOF
source ~/MoneyQA/qa.sh
```

`source ~/MoneyQA/qa.sh` again in every new Terminal window. Quit Money with ⌘Q in its
window (that is itself under test); only P-03 kills a process and it targets the disposable session’s PID. Wherever a
check says `money_open`, use `money_exec` instead if S-03 told you to.

After every relaunch, look at which book is open before going on: Money opens the book it
last had, or the first one in the folder, and a check names the book it means ("In QA
Home"). Switch with the switcher at the top of the sidebar.

Money keeps a few choices outside the data folder, which the run will change and section 6
puts back: this Mac's preferences (`$PREFS`: window place, last book, appearance, text size,
time-to-lock; S-01 moves the owner's aside so the run starts from the defaults) and, for a
book with a password, items in the login Keychain (services
`local.money.app.unlocked` and `local.money.app.touch-id`; Money removes them when the book
or its password goes).

The data folders this run uses, all under `~/MoneyQA`: `data` (the main one), `data-first`
(first launch), `data-migrate`, `data-guard`, `data-lock`. Never delete or reuse one unless
a check says so.

## 4. The test data

The checks build one book, **QA Home**, step by step, with figures chosen so every result
can be worked out by hand. If you ever have to rebuild it, this is all of it. Dates are
fixed in the past on purpose: results must not depend on the day you run this. (They assume
today is 1 April 2026 or later.)

**Accounts** (added with the balance left blank):

| Name | Category | Held at |
| --- | --- | --- |
| Checking | Cash | First Bank |
| Brokerage | Investment | Fidelity |
| House | Property | (blank) |
| Mortgage | Mortgage | First Bank |
| Visa | Credit card | (blank) |

**Snapshots** (Update balances):

| Account | Jan 1, 2026 | Feb 1, 2026 | Change | % |
| --- | ---: | ---: | ---: | ---: |
| Checking | 5,000.00 | 6,200.75 | +1,200.75 | +24.0% |
| Brokerage | 20,000.00 | 21,000.00 | +1,000.00 | +5.0% |
| House | 300,000.00 | 300,000.00 | 0.00 | 0.0% |
| **Assets** | **325,000.00** | **327,200.75** | +2,200.75 | +0.7% |
| Mortgage | 200,000.00 | 199,400.00 | −600.00 | −0.3% |
| Visa | 1,500.00 | 900.00 | −600.00 | −40.0% |
| **Liabilities** | **201,500.00** | **200,300.00** | −1,200.00 | −0.6% |
| **Net worth** | **123,500.00** | **126,900.75** | +3,400.75 | +2.8% |

**Bills** (Expenses):

| Date | Category | Amount | Payee | Notes |
| --- | --- | ---: | --- | --- |
| 2024-01-15 | Electricity | 100.00 | City Power | |
| 2024-03-10 | Groceries | 200.00 | Costco | |
| 2025-01-15 | Electricity | 120.00 | City Power | |
| 2025-01-20 | Groceries | 80.40 | Costco | |
| 2025-02-15 | Electricity | 110.00 | City Power | |
| 2025-02-18 | Internet | 60.00 | Fiberlink | |
| 2025-03-05 | Groceries | 150.25 | `costco ` | lower case, with a trailing space |
| 2025-03-09 | Housing | 1,000.00 | (blank) | |
| 2025-06-01 | Groceries | −20.00 | Costco | a refund: type `-20` |
| 2026-01-05 | Housing | 1,500.00 | First Bank | linked to Mortgage later (E-05) |
| 2026-01-10 | Groceries | 500.00 | Costco | |
| 2026-02-05 | Housing | 1,500.00 | First Bank | Pays debt: Mortgage |
| 2026-02-11 | Groceries | 300.00 | Costco | |

What these come to: **2025** total 1,500.65 in 7 bills; utilities (Electricity, Internet)
290.00; Groceries 210.65; Electricity 230.00; Housing 1,000.00; Internet 60.00. **2024**
total 300.00; utilities 100.00; Groceries 200.00. January to March 2025: 1,520.65 in 6
bills.

**Income** (Cash flow): 4,000.00 from "Employer" on each of 2026-01-15, 2026-01-30 and
2026-02-13. January 2026: received 8,000, spent 2,000, kept 6,000, rate 75.0%. February
2026: received 4,000, spent 1,800, kept 2,200, rate 55.0%. Both months: 12,000, 3,800,
8,200, 68.3%.

Passwords used (never a real one): `tulip-anchor-58`, `harbor-lantern-73`,
`lotus-river-26`, `lotus-river-27`.

**Entering a date:** date fields have three parts (Month, Day, Year) and a "Choose date"
calendar button. Click a part and type its digits, or use the calendar; before saving,
read the three parts back.

## 5. The checks

Tags: `[smoke]` is in the short pass; `[mac]` has never been seen working on a Mac (look
hard); `[net]` needs the internet; `[human]` needs a fingerprint; `[slow]` needs a wait.
Each check is *do* then **Expect**. Run them in order: later checks use what earlier ones
made.

**Shorter passes.** A *smoke* pass is section S and then every check tagged `[smoke]`, in
order (they are chosen so each has what it needs), then section 6. A *sections* pass is S,
B-08, and the sections asked for; C, D and E build the data the later sections read, so
run them first unless QA Home already has it.

### S. Setup

- **S-01** `[smoke]` **The Mac and the owner's app.** Run `sw_vers` and
  `sysctl -n hw.model` and note them for the report. Run `money_running`. If Money is
  running, it is the owner's: bring it to the front, press ⌘Q (it saves as it quits), and
  say so in the report. Then move the owner's preferences aside:
  `mv "$PREFS" ~/MoneyQA/prefs.backup.json 2>/dev/null || touch ~/MoneyQA/prefs.none`.
  **Expect:** `money_running` now says "not running"; one of `prefs.backup.json` or
  `prefs.none` exists in `~/MoneyQA`; `ls "$PREFS"` finds nothing.
- **S-02** `[smoke]` `[mac]` **The build opens.** If you were given a dmg, open it, copy its
  `Money.app` to `~/MoneyQA/Money.app` and run `export APP="$HOME/MoneyQA/Money.app"` before
  `source ~/MoneyQA/qa.sh` (in every Terminal window); otherwise test
  `/Applications/Money.app`. Run
  `money_open data-first`. If macOS refuses to open it because it can't check the
  developer, run `xattr -dr com.apple.quarantine "$APP"`, try again, and note it under
  `observations`. **Expect:** a Money window opens within 5 seconds showing "Welcome to
  Money".
- **S-03** `[smoke]` **Money is using the QA folder.** Run `money_log data-first 5`.
  **Expect:** the file exists and a line says `Money <version> started` and
  `data folder /Users/<you>/MoneyQA/data-first`. If there is no such log, quit Money, use
  `money_exec` in place of `money_open` for the whole run, and check again. If it still
  fails, **stop the run** and report this check as failed (rule 1).

### A. The app on a Mac

The first-launch screen from S-02 is showing.

- **A-01** `[mac]` **Dock icon.** Look at Money's icon in the Dock. **Expect:** a blue
  rounded square with a white folded-ribbon "M", the same size as its neighbours, with no
  light plate or border behind it.
- **A-02** `[mac]` **About Money.** Money menu › About Money. Compare with
  `defaults read "$APP/Contents/Info" CFBundleShortVersionString`.
  **Expect:** the panel reads "Version <version>" with that value and nothing in brackets, and
  its icon is the white "M" on blue (not noise, not a generic icon). Note it for the report. Close it.
- **A-03** `[mac]` **Small icon.** In Finder, show the folder holding `Money.app` in list
  view. **Expect:** the 16-pixel icon beside "Money" is a recognisable blue tile with a white
  "M", not coloured noise.
- **A-04** `[smoke]` **Menu bar.** Open each menu. **Expect:** Money (About Money,
  Settings… ⌘, , Hide, Quit ⌘Q); File (Add Bill… ⌘N, Add Income… ⌘I, Add Account… ⇧⌘N,
  Update Balances… ⌘U, New Book…, Import a Money File…, Export CSV…, Manage Books…, Lock
  Now ⇧⌘L); Edit (Undo, Redo, Cut, Copy, Paste, Select All); View (Overview ⌘1, Net Worth ⌘2,
  Expenses ⌘3, Cash Flow ⌘4, Projections ⌘5, Pay ⌘6, Retirement ⌘7, Go To… ⌘K,
  Toggle Sidebar ⌃⌘S);
  Window (Minimize ⌘M, Close ⌘W).
- **A-05** `[mac]` **Window chrome.** Look at the window's top-left corner, then drag a
  corner to make the window as small as it will go, then as large as the screen.
  Window › Fill works for the large size.
  **Expect:** the red, yellow and green buttons sit inside the window with nothing drawn
  under or touching them; the window stops shrinking at about 860 × 560 points; at every
  size the content re-lays out without blank or flickering areas.
- **A-06** **No book, no commands.** Press ⌘N, then ⌘2, then ⌘U. **Expect:** nothing opens
  and the first-launch screen stays.

### B. Books

- **B-01** `[smoke]` **First launch.** Read the first-launch screen. **Expect:** "Welcome
  to Money", "Create your first book", a "Book name" field holding "Home", a Colour row of
  six (Blue, Amber, Violet, Teal, Rose, Slate; Blue chosen), an Icon row of six (Book,
  House, Briefcase, Piggy bank, Sprout, Star; Book chosen), a Password field marked
  "Optional", the buttons "Create book" and "Import a Money file".
- **B-02** **Names that can't be used.** Clear the name and press "Create book"; then try
  `a/b`; then a name of 41 letters. **Expect:** each time an inline message under the
  field (or, for the long name, the field stops taking letters at 40), no book made
  (`money_books data-first` shows no `.json`), no crash.
- **B-03** **Password typed twice.** Name `QA First`. Type `one` in Password. **Expect:** a
  second field ("The same again") appears with "A forgotten password cannot be recovered:
  there is no reset, and nobody can open the book without it." Type `two` in it and press
  "Create book". **Expect:** a message that the two don't match, and no book. Clear both
  password fields.
- **B-04** `[smoke]` **Create the first book.** Name `QA First`, colour Teal, icon Star, no
  password, "Create book". **Expect:** the Overview opens, headed "QA First is a new, empty
  book", with three numbered steps (Add accounts, Record balances, Log bills), buttons
  "Start with bills" and "Add accounts", and the file named as "QA First.json". The
  switcher at the top of the sidebar reads "QA First" on a teal tile with a star.
  `money_books data-first` lists `QA First.json`, and `head -3` of it shows
  `"version": 2` and `"level": 1`.
- **B-05** **Every screen has an empty state.** Visit each screen from the sidebar.
  **Expect:** Net worth "No accounts yet" with "Add account"; Expenses "No bills yet" with
  "Add bill"; Cash flow "No income or bills yet" with "Add bill" and "Add income";
  Projections "No accounts to project" with "Add account"; Pay "No pay yet" with "Add
  person"; Retirement "No accounts to retire on" with "Add account". Press each button
  once: the right dialog opens; close it with Esc.
- **B-06** `[mac]` **Delete the last book.** Settings › All books › "Delete" beside QA
  First. **Expect:** a dialog "Delete the book “QA First”?" listing what Goes (its file,
  "which moves to the Trash") and what Stays, with Cancel the default. Press Return.
  **Expect:** the dialog closes and the book is still there. Open it again and press "Move
  QA First to Trash". **Expect:** at once, with no error banner, the first-launch screen,
  as on a new install, with nothing of QA First left on it; `money_books data-first`
  no longer lists `QA First.json`; the Trash (open it from the Dock) holds
  `QA First.json`. `money_log data-first` shows the Trash job and no failure.
- **B-07** `[mac]` **Put Back.** Quit Money (⌘Q). In the Trash, right-click
  `QA First.json` › Put Back. Run `money_open data-first`. **Expect:** the file is back in
  `data-first/Books`, and Money opens QA First (teal, star) or lists it in the switcher
  and opens it when chosen, empty as it was. Quit Money.
- **B-08** `[smoke]` **The main book.** Quit any Money still open, then run `money_open`
  (the folder `data`). **Expect:**
  the first-launch screen again. Create `QA Home`, Blue, House, no password. **Expect:**
  "QA Home is a new, empty book"; Settings › All books shows the folder
  `~/MoneyQA/data/Books/` (the full home path is fine too).
- **B-09** `[smoke]` **A second book.** Click the switcher (the book's name at the top of the
  sidebar). **Expect:** a menu headed "Books" listing QA Home with a tick, then "New
  book…", "Import a Money file…", "Manage books…". Choose "New book…". **Expect:** a dialog
  with Name, Colour, Icon, Password, and "Starts empty, in its own file, … Nothing is
  copied from your other books." Create `QA Child`, Violet, Piggy bank. **Expect:** QA
  Child opens, empty; the switcher lists both books; `money_books` lists both files.
- **B-10** **A taken name.** New book… with the name `qa home`. **Expect:** refused with an
  inline message (names are compared ignoring case); Cancel.
- **B-11** **Switch.** Choose QA Home in the switcher. **Expect:** QA Home opens (blue,
  house) with the tick on it; "Manage books…" opens Settings.
- **B-12** `[smoke]` **Rename.** Settings › All books › "Rename" beside QA Child; new name
  `QA Kid`. **Expect:** the dialog shows `QA Child.json → QA Kid.json` and "Its file is
  renamed to match."; after "Rename" the list and the switcher say QA Kid;
  `money_books` shows `QA Kid.json` and no `QA Child.json`.
- **B-13** **Colour and icon.** Settings › This book: choose Teal, then icon Briefcase.
  **Expect:** the switcher’s tile and selected sidebar accent change immediately. Hide
  the sidebar to see the updated tile in the toolbar, then show it and return to Blue and House.
- **B-14** **Sidebar.** Press ⌃⌘S. **Expect:** the sidebar hides and the book switcher
  moves into the toolbar; ⌃⌘S again brings the sidebar back. The toolbar's "Hide sidebar"
  button does the same.

### C. Net worth

In QA Home.

- **C-01** `[smoke]` **Add account, and another.** Press ⇧⌘N. **Expect:** Net worth opens
  with a dialog "Add account": Name (focused), Category, Current balance ("Optional.
  Recorded as today's balance…"), Held at; buttons Cancel, "Add another", "Add account".
  Type `Checking`, Category Cash, no balance, Held at `First Bank`, then press ⌘↩.
  **Expect:** the dialog stays open, a green line names the account just added, the name
  is empty and focused, the category and "First Bank" are kept, and Cancel now reads
  "Done".
- **C-02** `[smoke]` **The other four.** Still in the dialog, add Brokerage (Investment, Held at
  `Fidelity`), House (Property, Held at cleared), Mortgage (Mortgage, Held at
  `First Bank`), each with ⌘↩, then Visa (Credit card, Held at cleared) with Return.
  **Expect:** while typing in Held at, places already used are offered under the field;
  after Return the dialog closes; Net worth says "Record your first balances" (with no view
  tabs until the first snapshot is saved) and lists the five accounts directly below it.
  Each accessible row name includes “no balance yet”. On screen, look for the account names
  and categories.
- **C-03** **Add account refuses nonsense.** "Add account": press Return with the name
  empty; then name `X` with balance `abc`. **Expect:** an inline message each time, no
  account added, no crash. Esc closes the dialog and nothing was added.
- **C-04** `[smoke]` **First snapshot.** Press ⌘U. **Expect:** "Update balances" lists
  Checking, Brokerage and House under Assets and Mortgage and Visa under Liabilities
  ("Amounts owed"), under place headings, with a Date (today) and a Note. Set the date to
  Jan 1, 2026, note `QA start`, and type the amounts in these forms on purpose: Checking
  `5000`, Brokerage `20,000.00`, House `$300,000`, Mortgage `200000`, Visa `1,500`.
  **Expect:** the preview rounds the total to “New net worth $123,500”. Press "Save
  snapshot". **Expect:** "Total net worth on Jan 1, 2026" `$123,500`, Assets `$325,000`,
  Liabilities `$201,500`, "1 snapshot".
- **C-05** `[smoke]` **Second snapshot.** ⌘U again. **Expect:** every field is prefilled
  with the Jan 1 balance. Date Feb 1, 2026; Checking `6200.75`, Brokerage `21000`,
  Mortgage `199400`, Visa `900`, House untouched. Check the preview for `$126,901` and
  the exact change `+$3,400.75`. Save. **Expect:** “Total net worth on Feb 1, 2026” `$126,901`,
  an upward arrow with “$3,401 (2.8%) since Jan 1”, Assets `$327,201`, Liabilities
  `$200,300`, "2 snapshots". On the Overview tab below the chart, check Liquid net worth
  `$26,301` (Checking `$6,200.75` + Brokerage `$21,000.00` − Visa `$900.00`), Investable
  net worth `$26,301`, the debt rule line "Credit cards reduce all three figures. The
  mortgage reduces total only.", the two rings (All assets `$327,201` and Liquid assets
  `$27,201`), and the shared Assets by class table.
- **C-05a** `[smoke]` `[mac]` **Overview drills, Review accounts, and Net worth choices.**
  On Net worth › Overview, click the Liquid net worth figure. **Expect:** a drill-down
  showing the exact equation (`$27,200.75` assets − `$900.00` credit cards = `$26,300.75`)
  and every contributing account; click `‹ Overview` to return. Click `Total net worth on
  Feb 1, 2026 ›` in the summary headline. **Expect:** Total net worth drill-down; return to
  Overview. Click an asset class row (e.g. `Taxable`). **Expect:** the class detail page
  listing Brokerage; return to Overview. Press `Review accounts`. **Expect:** "Where
  accounts count" listing all five accounts with their defaults; press `Change` on
  Brokerage, toggle **Split by class**, choose `Commodities` with `25`%, check the live
  two-row preview, and press **Save**. **Expect:** Brokerage now reads `Taxable +
  Commodities`; returning to Overview shows a Commodities slice in the rings and table
  with a reconciliation note, and clicking `Commodities` shows the "How Brokerage is split"
  card. Reset Brokerage back via `Change` › `Use category defaults` › `Save`. Check the
  info (`i`) popovers ("About net worth" and "About asset classes") open and dismiss with
  Esc, and resize the window to its minimum width (860×560) to confirm the two compact
  rings sit above `Amounts and shares` (which scrolls to and focuses the 5-column table).
- **C-06** `[smoke]` **The accounts table.** Tab "Accounts", comparing Jan 1, 2026 with
  Feb 1, 2026. **Expect:** every row of section 4's snapshot table, to the cent: e.g.
  Checking `$5,000.00`, `$6,200.75`, `+$1,200.75`, `+24.0%`; Assets `+$2,200.75`, `+0.7%`;
  Mortgage `−$600.00`, `−0.3%`; Liabilities `−$1,200.00`, `−0.6%`; Net worth
  `$123,500.00`, `$126,900.75`, `+$3,400.75`, `+2.8%`. Amounts owed have no minus sign;
  the falls in Mortgage and Visa are in the gain colour (green), not red. A row needn’t
  repeat the category when it matches the account name, as with Mortgage.
- **C-07** **Places.** Look at the table's headings. **Expect:** under Assets the groups
  First Bank (Checking), Fidelity (Brokerage) and "No place" (House) last; under
  Liabilities First Bank (Mortgage) and "No place" (Visa); First Bank is marked as also
  being under the other half; each group has a subtotal in both columns and its change.
  Click the Fidelity heading. **Expect:** its account folds away and the totals don't
  change; click again to unfold.
- **C-08** **The chart.** Hover over the "Net worth over time" chart; switch "Chart lines"
  to "Assets & liabilities". **Expect:** two points (Jan 1 and Feb 1, 2026). The readout
  below the axes follows the pointer. Net worth reads `$124K` for Jan 1 and `$127K` for
  Feb 1. The switch keeps Net worth and adds two lines for Assets and Liabilities.
  On Feb 1 these read `$327K` and `$200K`. Check all three lines and the top axis label
  stay visible at minimum and default width.
- **C-09** **Same date replaces.** ⌘U, date Feb 1, 2026. **Expect:** a line "There's
  already a snapshot on Feb 1, 2026. Saving replaces its balances and note." and the
  button reads "Replace snapshot". Change Visa to `950`, save. **Expect:** still "2
  snapshots", Liabilities `$200,350`. Do it again with Visa `900`. **Expect:** Liabilities
  `$200,300` again.
- **C-10** **A blank is not zero, and a negative net worth.** ⌘U, date Mar 1, 2026, clear
  House's field, save. **Expect:** "3 snapshots"; "Net worth on Mar 1, 2026" `−$173,099`
  in the loss colour with a real minus sign; in the table House has no balance for Mar 1
  (a dash or a blank, never `$0.00`). Open ⌘U again and choose Mar 1. Check House is
  still blank even though Feb 1 had `$300,000`. Add the note `House omitted`, replace
  the snapshot, then repeat the replacement without edits. Quit and reopen. Check the
  Mar 1 blank, note and net worth all survived. In a fresh ⌘U, enter Visa `925`, then
  change the date between Feb 1 and Mar 1. Visa stays `925` while the untouched House
  and Note fields follow the date. Cancel.
- **C-11** **Snapshots: list and delete.** Tab "Snapshots". **Expect:** columns Date,
  Note, Recorded by, Net worth, Change; three rows newest first; "Typed" in Recorded by;
  the Jan 1 row has the note "QA start" and "First" in Change. Select Mar 1, 2026 and
  press "Delete". **Expect:** "Delete the snapshot of Mar 1, 2026?" with Cancel the
  default. Press "Delete snapshot". **Expect:** two rows; the headline is `$126,901`
  again.
- **C-12** **Edit a snapshot.** Select Feb 1, 2026, "Edit", set the note to `QA second`,
  save. **Expect:** the note shows in the row and balances are unchanged. Open Edit on
  that row again and set the date to Jan 1. Check it warns about replacing the Jan 1
  record. The form keeps the Feb 1 balances and `QA second` note for the move. Cancel.
- **C-13** **Compare either way round.** Tab "Accounts": set "Compare" to Feb 1, 2026 and
  "With" to Jan 1, 2026. **Expect:** while both dates are Feb 1 the change is zero.
  Once Jan 1 is chosen, the pickers show Jan 1 and then Feb 1. The changes read the
  same as in C-06, earlier to later.
- **C-14** **An account's page.** Click the Checking row. **Expect:** a page headed
  "Checking" with "First Bank", a back button to Net worth, "Balance on Feb 1, 2026:
  $6,200.75", an upward arrow with “$1,200.75 (24.0%) since Jan 1”, a chart, "Edit
  account" and "Add holding". The back button returns to the table.
- **C-15** **Edit account.** On Visa's page, "Edit account", rename it `Visa Card`, Save.
  **Expect:** the page and the table say Visa Card. Rename it back to `Visa`.
- **C-16** **A debt's page.** Open Mortgage. **Expect:** "Owed on Feb 1, 2026:
  $199,400.00", its history, no Holdings section and no "Add holding".
- **C-17** **Holdings.** On Brokerage's page, "Add holding". **Expect:** "What it is"
  offers Ticker, Crypto, Metal, Other. Ticker `VTI`, Shares `10`, Value today `3000`.
  **Expect:** a line "Brokerage after this: $18,000.00 of $21,000.00 left unallocated."
  Press "Add another"; choose Other, name `Bond fund`, amount `5000`; "Add holding".
  **Expect:** “Holdings $8,000.00”, “Unallocated $13,000.00” and “38.1% in 2 holdings”.
  In a wide window check VTI (Held `10`, price `$300.00`, weight `14.3%`, `$3,000.00`),
  Bond fund (`23.8%`, `$5,000.00`) and Unallocated (`61.9%`, `$13,000.00`). These add
  up to the balance in the page headline, `$21,000.00`. There’s no separate total row.
- **C-18** **Shares must be a number.** "Add holding", Ticker `AAA`, Shares `0,05`.
  **Expect:** refused with a message about using a point for decimals; nothing added.
  Cancel.
- **C-19** **Holdings above the balance.** Add an Other holding `Extra` of `20000`.
  **Expect:** the dialog warns that the holdings would come to more than the balance but
  lets you add it. Add it. **Expect:** an amber note that the holdings come to
  `$28,000.00`, `$7,000.00` more than the balance of `$21,000.00` recorded on Feb 1, 2026,
  with a button "Record $28,000.00 as today's balance" (don't press it). Open Extra and
  remove it. **Expect:** it asks first; afterwards the page is as in C-17.
- **C-20** **Cost basis.** Set "Holdings view" to "Cost and gain". **Expect:** columns
  Value, Cost basis and Unrealized gain. The coloured dots align with VTI and Bond fund.
  Hover over the holding name to read “Cost basis not entered” without clipping.
  Click “Add cost” for VTI (accessible name “Add cost for VTI”). Enter a cost of `2400`.
  **Expect:** VTI: cost `$2,400.00`, gain `+$600.00`; Bond fund shows a dash and the note
  says a dash means no cost was entered. Set the view back to "Holdings".
- **C-21** **Holdings across accounts.** Net worth › tab "Holdings". **Expect:** "Current
  holdings", "2 holdings in 1 account", `$8,000.00`; rows Bond fund (`62.5%`,
  `$5,000.00`) and VTI (10 shares, `37.5%`, `$3,000.00`); a note "Brokerage has
  $13,000.00 unallocated." with "Review balances". "Group holdings" › by kind regroups
  the same total. Click VTI. **Expect:** its own page listing Brokerage; go back.
- **C-22** **A debt in credit, and an overdrawn account** (in QA Kid, so QA Home's figures
  stay as they are). Switch to QA Kid. Add account `Store Card`, Credit card, Current
  balance `-120`; add account `Spending`, Cash, Current balance `-50`. **Expect:** both
  are accepted. Compare the typed minus and digits at the usual and Largest text
  sizes. Net worth shows Store Card as `$120.00 credit` in the ordinary ink, with
  no minus sign and not in red; Spending as `−$50.00` in the loss colour; Liabilities
  reads as a credit of $120; net worth `$70` (−50 + 120). Store Card's page says "Owed on
  <today>: $120.00 credit".
- **C-23** **Delete or archive.** Still in QA Kid: add account `Temp` with no balance,
  open it, and use "Edit account" › "Delete account". **Expect:** it asks first, and then
  Temp is gone for good (it had no history). Use ⌘U to give today’s snapshot the note
  `Card in credit` and replace it. Open Store Card › "Edit account" › "Archive account".
  **Expect:** Store Card remains visible, marked archived, because it contributes to the
  displayed total. “Show archived accounts” only appears for additional hidden rows.
  Press ⌘U. Today’s record includes the archived credit, Spending and the note. Choose
  a new date and check only active accounts are offered. Return to today, check the
  preview is `$70`, then use “Replace snapshot” without edits. Quit and reopen. Verify
  Store Card still has `$120.00 credit`, Spending `−$50.00`, net worth `$70`, and the
  note remains in Snapshots. Switch back to QA Home.
- **C-24** **The switcher adds books up.** Open the switcher. **Expect:** QA Home
  `$126,901`, QA Kid with its own net worth, and a line adding the two (both are USD).
  Close it.
- **C-25** `[smoke]` `[mac]` **Amounts group as they are typed.** In QA Home, "Add
  account", name `QA Comma`, click into Current balance and type `1234567.5`. **Expect:**
  the commas appear while you type, without leaving the field: `1`, `12`, `123`, `1,234`, …
  ending `1,234,567.5`, the cursor at the end throughout. Press ← nine times. **Expect:** the
  cursor moves one digit a press (the point counts as one) and passes a comma together with
  the digit before it: it rests after a comma (`1,|234`), never between a digit and the
  comma that follows it, and a comma can't be selected on its own. Press → once (just after
  the `1`, drawn after its comma) and type `9`. **Expect:** `19,234,567.5`. Press Delete
  (⌫). **Expect:** `1,234,567.5` (the `9` went: with the cursor after a comma, Delete takes
  the digit before the comma). Press forward delete (fn-Delete, ⌦). **Expect:**
  `134,567.5` (the `2`, the digit after the comma, went; a comma is never deleted on its
  own, and the commas are drawn again for what is left). ⌘Z. **Expect:** `19,234,567.5`:
  the Delete and the forward delete were one run of deleting, and one ⌘Z gives both back
  (this is expected, not a fault). Drag across `4,567`, ⌘C, then
  in Name ⌘A and ⌘V. **Expect:** Name reads `4567`: a grouped field copies its digits
  without the commas (this is expected, not a fault). Type the name `QA Comma` again. In
  Current balance run `printf 9876543.21 | pbcopy`, then ⌘A and ⌘V. **Expect:**
  `9,876,543.21`. ⌘A, type `-2500`. **Expect:** `-2,500`. ⌘A, type `$1234`. **Expect:**
  `$1,234`. Run `printf 1,234,567.50 | pbcopy`, then ⌘A and ⌘V. **Expect:**
  `1,234,567.50`, looking exactly as pasted. Click just after the `1` and type `8`.
  **Expect:** `18,234,567.50`: a correctly grouped number you paste keeps regrouping. ⌘Z
  twice. **Expect:** `$1,234` (one ⌘Z for the `8`, one for the paste). ⌘A, type `1234`,
  then `,`. **Expect:** `1234,` exactly: a comma you type, or paste out of place, turns the
  grouping off, and the field shows what you typed. Type `567`.
  **Expect:** `1234,567`, never `1,234,567`. Press Delete (⌫) four times. **Expect:**
  `1,234`: with your comma gone the grouping is back. ⌘A, type `12000.00` (**Expect:**
  `12,000.00`); run `printf 12,34 | pbcopy`, then ⌘A and ⌘V. **Expect:** `12,34` exactly
  as pasted. ⌘A, type `0,05` and press Return. **Expect:** the field reads `0,05`, the
  dialog stays open with "Check the commas: use 1,234,567.89." under the field, and no
  account is added. Esc. On Brokerage's page, "Add holding", Shares `1234.5`. **Expect:**
  `1,234.5`. ⌘A, type `2,5000` and press Return. **Expect:** `2,5000` as typed, never
  `25,000`, refused with a message under Shares, and nothing added. Esc. On Projections
  choose the view "Regular investment": ⌘A in Amount, type `1500` (**Expect:** `1,500`),
  click just after the `1` and press forward delete (fn-Delete, ⌦). **Expect:** `100`
  (the `5`, the digit after the comma, went). ⌘Z (**Expect:** `1,500`). Then ⌘A and Delete
  (⌫) to leave Amount empty, and choose the view "Scenarios" again.

### D. Expenses

In QA Home. The bills are in section 4.

- **D-01** `[smoke]` **Add bill.** From Overview press ⌘N. **Expect:** Expenses opens
  with "Add bill". The fields are Amount, Payee, Category, Pays debt ("None"), Date
  (today), Tags and Note. The buttons are Cancel, "Add another" and "Add bill". Focus
  starts on Category. Press ↓ to open it, type `ele` and press Return. Tab to Amount,
  enter `120`, then enter City Power and Jan 15, 2025. With the date still focused,
  press ⌘↩. **Expect:** the dialog stays open, a line reads "Added City Power ·
  Electricity · $120.00 · Jan 15, 2025.", the date and category are kept, the other
  fields are cleared and Cancel reads "Done". Focus returns to Category.
- **D-02** `[smoke]` **A run of bills by keyboard.** Park the pointer over where the
  category menu opens. Enter the rest of the 2024 and 2025 bills from section 4 without
  moving the pointer. Open Category with ↓ before typing a prefix, use Return to choose,
  then Tab through the fields. Confirm that the typed category stays selected even when
  the menu scrolls. Tab stops depend on Keyboard navigation (R-04). Use ⌘↩ after each
  bill and Esc to finish. **Expect:** each bill is saved once. Choose 2025 in "Spending
  period". **Expect:** "7 bills", newest first. The blank Payee reads "Housing". Choose
  2024 and check for 2 bills.
- **D-03** **Add bill refuses nonsense.** In "Add bill" press Return on an empty
  Amount, then try `12..3` and `abc`. **Expect:** the inline error stays readable
  with the pointer over Amount and nothing is saved. Choose Other and enter `($5)`
  dated January 1 of the current year. **Expect:** it saves as a refund. A monthly
  average below 50 cents in magnitude shows cents and its sign. A lone $5 refund
  averaged over 12 months reads `−$0.42`. Delete the test bill.
- **D-04** `[smoke]` **A year's figures.** Choose 2025, "All spending". **Expect:**
  Spent `$1,501`, up `$1,201` (400%) vs. 2024. Utilities `$290`, up `$190` (190%).
  Check for upward arrows and a monthly average of `$125` over 12 months. Hover or focus the figures to verify
  `$1,500.65`, `$290.00` and `$125.05`.
- **D-05** **By month.** Hover January, March and June. With Keyboard navigation on,
  focus the chart and move between months with the arrows. **Expect:** the readout
  stays clear of the plot and axes. January shows Utilities `$120.00`, Other spending
  `$80.40`, Total `$200.40` and Last year `$100.00`. March shows `$0.00`, `$1,150.25`,
  `$1,150.25` and `$200.00`. June has a `−$20.00` refund below zero. Utilities sit under
  other spending and the tick marks the prior year.
- **D-06** **By category.** **Expect:** Housing `$1,000` (2024: nothing); Utilities `$290`
  against `$100`, `+$190`; Groceries `$211` against `$200`, `+$11`. Utilities opens into
  Electricity `$230` and Internet `$60`.
- **D-07** **Utilities only.** Switch "Show" to "Utilities only". **Expect:** Spent `$290`,
  the list shows 3 bills (two City Power, one Fiberlink), only January and
  February have utility spending. Switch back to "All spending".
- **D-08** **Month by category.** Choose "Month by category". **Expect:** a labelled,
  rounded grid for 2025. Hover the cells or select rows with the keyboard to check the
  exact figures. Electricity has 120.00 in Jan and 110.00 in Feb, Groceries 80.40 in
  Jan, 150.25 in Mar and −20.00 in Jun, Housing 1,000.00 in Mar, Internet 60.00 in Feb.
  Check the grand total of 1,500.65 here and in the CSV (G-02).
- **D-09** **Filter and search.** Tab "Bills": set Category to Groceries. **Expect:** 3
  bills. Set it back to "All categories" and type `fiber` in "Search bills". **Expect:**
  the one Fiberlink bill. Clear the search.
- **D-10** **Edit a bill.** Double-click the Feb 18, 2025 Fiberlink row or select it
  and press Return or "Edit". Set Note
  to `QA note`; save. **Expect:** "Edit bill" opened with every field as entered; after
  saving, the row is unchanged but for the note, and Spent is still `$1,501`.
- **D-11** **Delete a bill.** In Add bill enter `1.00` and Other. Clear a date segment,
  then press Return. **Expect:** the dialog stays open with an error. Enter Dec 30,
  2025 and press Return in the date. **Expect:** it closes and saves one bill. Spent
  in 2025 becomes `$1,502` (`$1,501.65`). Select that row and click "Delete". **Expect:** "Delete
  this bill?" naming its category, amount and date; after "Delete bill" the list has 7
  bills and Spent is `$1,501`.
- **D-12** **Categories.** "Categories". **Expect:** thirteen: Electricity, Gas, Water,
  Internet, Phone, Trash marked "Utility", and Housing, Insurance, Groceries, Transport,
  Subscriptions, Health, Other not; Electricity says "Utility · 3 bills" and has "Archive"
  but no "Delete". "New category": `Pets`, not a utility. **Expect:** Pets is listed with
  "No bills" and a "Delete"; delete it. "Edit" Internet and untick Utility. **Expect:**
  after "Done", Utilities for 2025 is `$230`. Tick it again. **Expect:** `$290`.
- **D-13** **Tags are chips.** Edit the Jan 20, 2025 Costco bill: in Tags type `trip`.
  **Expect:** a list under the field offering `Create "trip"`. Press Tab. **Expect:**
  "trip" becomes a chip with an "x" and the field keeps the focus. Save. Edit the Mar 5,
  2025 bill: type `tr`. **Expect:** the list offers "trip"; Tab takes it. Type `Shared,`.
  **Expect:** the comma makes "Shared" a chip. Save. Edit the Mar 9, 2025 Housing bill:
  type `shared` and Tab. **Expect:** the chip reads "Shared" (the first spelling). Save.
  **Expect:** the bill list now has a Tags column showing chips, and the toolbar has a
  Tags control.
- **D-14** **Chips by keyboard and mouse.** "Add bill": in Tags type `a,b,`. **Expect:**
  chips "a" and "b", even when "Shared" is suggested. Press Backspace in the empty field. **Expect:** "b" goes. Click the "x" on
  "a". **Expect:** none left. Press Esc. **Expect:** the dialog closes and no bill or tag
  was added.
- **D-15** **Filter by tag.** Period 2025. Open the toolbar's Tags menu and tick "trip".
  **Expect:** Spent `$231` (`$230.65`); the third figure is the tag's total across all
  years (`$230.65`) in place of the monthly average; the list shows 2 bills. Tick "Shared"
  too, with "Bills with any of them". **Expect:** Spent `$1,231` (3 bills). Choose "Bills
  with all of them". **Expect:** Spent `$150` (1 bill). Choose "Show all bills".
  **Expect:** `$1,501`.
- **D-16** **Rename, merge, delete tags.** Tags menu › "Manage tags…". **Expect:** "trip"
  "2 bills · $231 in all years" and "Shared" "2 bills · $1,150 in all years". Rename
  "trip" to `Travel`. **Expect:** "Travel" with the same bills. Rename "Travel" to
  `shared`. **Expect:** one tag, "Shared", "3 bills · $1,231 in all years". Delete it.
  **Expect:** it asks or says the bills stay; afterwards 2025 still has 7 bills, and the
  Tags column and control are gone (the book has no tags).
- **D-17** **Periods.** Open "Spending period". **Expect:** "Calendar years" (this year
  down to 2024), "Through today" with "Last 12 months", then "Last 12 full months"
  below the separator and
  "Choose dates…". Choose dates: From Jan 1, 2025, Through Mar 31, 2025. **Expect:** the
  fields show those dates and the summary shows 6 bills and $1,520.65. "Show spending". **Expect:**
  the page shows those dates, Spent `$1,521`, and the chart has three months. Open Choose
  dates again with Through before From. **Expect:** an inline message and nothing applied.
  Choose "Last 12 months". **Expect:** the page names the dates it covers (ending today)
  and can be empty with no comparison. After D-29, revisit a period with bills in
  both years and check the comparison dates. Return to 2025.
- **D-18** **Payees.** Tab "Payees" (2025). **Expect:** "4 payees": "No payee" 1 bill
  `$1,000.00`; City Power 2 bills `$230.00`; Costco 3 bills `$210.65` (the lower-case one
  with a trailing space is counted with the others); Fiberlink 1 bill `$60.00`; a total
  line "All 4 payees, 7 bills, $1,500.65". Type `cost` in "Find a payee". **Expect:** only
  Costco. Clear it, double-click Costco (or click it and press Return: one click only
  selects the row). **Expect:** the Bills tab under a "Costco" chip with 3 bills; removing
  the chip shows all 7.
- **D-19** **Budgets: set.** Switch "Expenses view" to "Budgets". **Expect:** "No budgets
  yet" with "Set budgets". Set "Budget year" to 2025, then "Set budgets" (or "Edit
  budgets"). **Expect:** "Set budgets" saying the targets apply to all of 2025 and carry
  forward, with a row per category. Groceries `100` Monthly, Electricity `100` Monthly,
  Housing `1200` Yearly. "Save budgets".
- **D-20** **Budgets for a month.** Choose "Month" and January 2025. **Expect:** the
  summary shows "Over budget" `$0.40`. Groceries shows `$80.40` of `$100` and "$19.60
  under". Electricity shows `$120.00` of `$100` and "$20.00 over". Yearly budgets includes
  Housing with its target `$1,200`.
- **D-21** **Budgets for the year.** Choose "Year". **Expect:** Groceries `$210.65` of
  `$1,200` (12 × $100), `$989.35` under. Electricity `$230.00` of `$1,200`, `$970.00`
  under. Housing `$1,000.00` of `$1,200`, `$200.00` left. For the current year the
  switches read "This month" and "This year".
- **D-22** **Budgets grid and a category's bills.** Choose "Grid". **Expect:** months
  across, three categories down, January's Electricity marked over. With January
  chosen the first page uses the available columns. Check next and previous months.
  Return to "Month", January, and click Groceries. **Expect:** Spending opens on
  January 2025 with a Groceries chip and the one $80.40 bill. Hover the single month
  and check the readout clears the sidebar and chart axes. Return to Budgets. The
  original Spending period (2025) is retained.
- **D-23** **Budgets carry forward.** Set "Budget year" to 2026. **Expect:** the same
  three targets. "Edit budgets", clear Electricity's amount, save. **Expect:** 2026 has
  no Electricity budget; 2025 still has all three.
- **D-24** **A reminder.** Switch to "Recurring bills". **Expect:** "No recurring bills
  yet" with "New reminder" (and bills offered to repeat). "New reminder": Payee
  `Water Works`, Category Water, Repeat "Every month", First reminder three days ago.
  **Expect:** the form says "Money never adds a bill automatically." Save. **Expect:**
  "Usually logged by now" lists Water Works with "Skip once", "Use existing" and
  "Log bill". The accessible names include Water Works. Check that the Reminders
  table shows it as Monthly and the number of bills has not changed.
- **D-25** **Skip once, and undo.** Press "Skip once". **Expect:** Water Works leaves
  "Usually logged by now", a line says it was skipped, with Undo, and the next reminder is
  a month later. Press Undo. **Expect:** it is due again.
- **D-26** **Log the bill.** Click "Log bill" for Water Works. **Expect:** "Add bill" with payee
  Water Works, category Water and the due date (three days ago) filled
  in. Change the date to today, enter `45` and choose "Add bill".
  **Expect:** Water Works is no longer due; its row shows last logged today for `$45.00`
  and the next reminder a month after the first; the bill is in Spending for this year.
- **D-27** **Use a bill already logged.** Add a bill: `30`, payee `Gym`, Health,
  yesterday. Then "New reminder": payee `Gym`, Health, every month, first reminder
  yesterday. On the due reminder press "Review" for the possible match
  (accessible name "Use an existing bill for Gym"). **Expect:** "Use
  the bill you logged?" showing the $30.00 Gym bill and saying that using it clears the
  reminder and leaves spending unchanged. "Use this bill". **Expect:** the reminder is no
  longer due and there is still exactly one Gym bill.
- **D-28** **Pause and delete a reminder.** Open the Gym reminder, choose
  "Pause reminder" and then "Save changes".
  **Expect:** it leaves the Active list and shows under "Reminder status" › Paused. Open
  it again and delete it. **Expect:** "Delete this reminder?" saying every bill logged
  stays, Cancel the default; after "Delete reminder" it is gone and the Gym bill remains.
- **D-29** `[smoke]` **Pays debt.** Enter the four 2026 bills from section 4; for the Feb 5 one open
  "Pays debt". **Expect:** the list offers None and Mortgage, and not Visa, Checking,
  Brokerage or House. Choose Mortgage and press ⌘↩. **Expect:** the next form keeps the date
  and category but resets "Pays debt" to None. Close it. In the bill list that bill
  carries a "Pays Mortgage" line; Spent for the period still counts it in full.
- **D-30** **The year stays put.** On Expenses, view Spending with "Spending period" 2026.
  Note exactly where "Expenses", the thin divider after it, "2026" and its ⌄ are. Switch
  the view to Budgets (with "Budget year" 2026), then back, several times, then to
  Recurring bills. **Expect:** on Spending and Budgets the title, the divider, the year
  and its ⌄ are in the same place, the same size and the same distance apart (the year
  doesn't move toward the divider, the ⌄ doesn't move toward the year); on Recurring bills
  the year is gone and the title hasn't moved. Do the same with the sidebar hidden
  (⌃⌘S) and with the window as small as it goes, then show the sidebar again and drag the
  window back to the size it had.

### E. Cash flow

- **E-01** **Before any income.** Press ⌘4, set "Cash flow period" to 2026, switch the
  view to "Income". **Expect:** "No income recorded for 2026", an "Add income" button, a
  link to the period's bills, and "There’s no savings rate until you record income."
- **E-02** `[smoke]` **Add income.** Press ⌘I. **Expect:** "Add income": Amount, Source,
  Date (today), Note; Cancel, "Add another", "Add income". Enter `4000`, `Employer`, Jan
  15, 2026 and press ⌘↩; then `4000`, typing `E` in Source. **Expect:** "Employer" is
  offered under the field; take it. Date Jan 30, 2026, ⌘↩. Then `4000`, Employer, Feb 13,
  2026, Return with the date still focused. **Expect:** the dialog closes and the
  Income list shows "3 entries", newest first, `$4,000.00` each. Open Add income again
  and try a valid amount with an incomplete date. Return must leave it open with an
  error and no new receipt. Cancel.
- **E-03** **Income must be positive.** "Add income" with amount `-5`, then `0`, then
  `abc`. **Expect:** an inline message each time and nothing saved. Esc.
- **E-04** `[smoke]` **Two months.** View "By month"; "Cash flow period" › "Choose dates…":
  Jan 1, 2026 through Feb 28, 2026. **Expect:** Income received `$12,000`; Spent `$3,800`
  ("4 bills"); Kept `$8,200`; Savings rate `68.3%`. In the table, February: `$4,000.00`,
  `$1,800.00`, `$2,200.00`, `55.0%`; January: `$8,000.00`, `$2,000.00`, `$6,000.00`,
  `75.0%`. The note under the table says spending includes `$1,500.00` in payments linked
  to loans.
- **E-05** **Link the January payment.** In Expenses, edit the Jan 5, 2026 First Bank
  bill and set "Pays debt" to Mortgage. Return to Cash flow (the same dates; choose them
  again if they were reset). **Expect:** every figure of E-04 is unchanged, and the note
  now says `$3,000.00` in payments linked to loans.
- **E-06** **A month's detail.** Click the January row. **Expect:** a dialog "January
  2026": Income received `$8,000.00`; Spent on all bills `$2,000.00`; Of which, linked
  loan bills `$1,500.00`; Kept `$6,000.00`; Savings rate `75.0%`; buttons to view the 2
  income entries, all 2 bills and the 1 linked loan bill; "Add income"; "Done".
- **E-07** **From a month to its bills.** In that dialog press the button that views all
  bills. **Expect:** Expenses › Spending › Bills showing the two January 2026 bills under
  a removable date chip. Remove the chip. **Expect:** Spending is back on the period it
  had before.
- **E-08** **A missing loan payment.** Cash flow, period 2026 (the calendar year).
  **Expect:** the mortgage was paid in January and February and no bill is linked in
  March: Kept and Savings rate at the top read "—" (incomplete) rather than a figure, a
  notice names Mortgage (or says the loans need checking) with "Link a bill" and "Log
  bill" or a review button, and in the table March and each later completed month
  shows "—" for Kept and the rate. Months with no bills or income show dashes for
  all four amounts. January and February keep their figures from E-04.
- **E-09** **Link a bill to the loan.** Add a bill: `1500`, First Bank, Housing, Mar 5,
  2026, Pays debt None. In Cash flow (2026) use "Link a bill" for March (through the
  review of months if there is one). **Expect:** "Link a bill to Mortgage" asking for a
  bill already logged in March 2026 and listing the Mar 5 bill. Choose it, "Link bill".
  **Expect:** March now shows Spent `$1,500.00` counted once and leaves the missing
  list. April (if it has ended) is still missing. Income, Kept and the rate are
  blank. Open March and verify the explanation about missing income. Add a March
  receipt for `4000`. **Expect:** March shows Kept `$2,500.00` and a rate of `62.5%`.
  Delete this test receipt.
- **E-10** **Log the missing bill.** If a later month is still missing, use "Log bill"
  for it. **Expect:** "Add bill" opens with "Pays debt" already Mortgage. Amount `1500`,
  payee `First Bank`, category Housing, a date in that month; save. **Expect:** that month
  is no longer missing. (If no month is missing, mark this check blocked.)
- **E-11** **The income list.** View "Income", period 2026. **Expect:** "Use a recent
  entry" offers the Employer entry; an "All sources" filter (accessible name "Income source"), a Date heading that sorts
  newest or oldest first when pressed. Click the Feb 13 entry. **Expect:** "Edit income"
  with its fields. Set the note to `QA pay` and save. **Expect:** the note shows in the
  list. Recent Employer choices for $4,000.00 clearly distinguish "QA pay" and "No
  note". Open each, confirm the correct note is filled, then cancel.
- **E-12** **Delete income.** Add income `1.00`, source `Mistake`, today. Open it and
  delete it. **Expect:** it asks first; afterwards the entry is gone and "Mistake" is not
  left in the source filter.

### F. Saved vs grew

- **F-01** **Money in and out.** Net worth › tab "Saved vs grew", with "Earlier snapshot"
  Jan 1, 2026 and "Later snapshot" Feb 1, 2026. Press "Enter amounts" (or "Edit
  amounts"). **Expect:** "Money in and out", "From the start of Jan 1 to the start of Feb
  1, 2026."; a field for Checking and Brokerage ("Deposits less withdrawals"), House
  ("Purchases less sales") and Visa ("Payments less new debt"); Mortgage has no field but
  a "From 1 bill" button reviewing the linked payment, net paid in `+$1,500.00`; "A blank means unknown.
  Enter 0 for none."
- **F-02** **Known and unknown.** Type Checking `1000`, Brokerage `500`, leave House and
  Visa blank, "Save amounts". **Expect:** Checking: net paid in `+$1,000.00`, growth and
  costs `+$200.75`, change `+$1,200.75`. Brokerage: `+$500.00`, `+$500.00`, `+$1,000.00`.
  Mortgage (marked Debt): `+$1,500.00`, `−$900.00`, `+$600.00`. House and Visa show only
  their change (`$0.00` and `+$600.00`), with nothing claimed for paid in or growth, and
  the banner says two accounts have no entry. The total for three accounts with
  entries reads `+$3,000.00`, `−$199.25` and `+$2,800.75`.
- **F-03** **All known.** "Edit amounts": House `0`, Visa `600`, save. **Expect:** Visa
  `+$600.00`, `$0.00`, `+$600.00`; House all `$0.00`; totals: net paid in `+$3,600.00`,
  growth and costs `−$199.25`, change to net worth `+$3,400.75`.
- **F-04** **A debt's payments.** "Edit amounts", press Mortgage's review button.
  **Expect:** "Mortgage payments", "Jan 1 through Jan 31, 2026", the Jan 5 First Bank bill
  of `$1,500.00`, "Link a bill", an Adjustment field and "Net paid in +$1,500.00". Type
  `-200` in the adjustment. **Expect:** "Net paid in +$1,300.00". Cancel, and cancel Money
  in and out. **Expect:** the table is as in F-03.
- **F-05** **A snapshot inside the span asks first.** ⌘U, date Jan 15, 2026, "Save
  snapshot". **Expect:** a question ("Change these snapshots?") saying amounts between
  snapshots would be removed. Cancel the question, check Jan 15 is
  retained and cancel the form. **Expect:** still 2
  snapshots, and F-03's amounts are still there.

### G. CSV export

- **G-01** **The dialog.** Expenses, period 2025, tab "Bills", "Export CSV". **Expect:**
  "Export CSV" with Bills selected in the Bills / Snapshots switch (accessible name
  "What to export"), a Period naming 2025, "Include tags" and
  "Include notes", a preview "7 bills · $1,500.65" with the columns Date, Payee, Category,
  Amount (USD) and dates written like `2025-06-01`, the line "Anyone with the CSV can read
  it. Money saves it without a password." and "Choose location".
- **G-02** `[mac]` **Save it.** "Choose location". **Expect:** the Mac's save panel with
  the name "QA Home - Bills - 2025.csv". Save it in `~/MoneyQA/files`. **Expect:** a
  notice "Exported 7 bills to QA Home - Bills - 2025.csv." with "Show in Finder". In
  Terminal in `~/MoneyQA/files`, verify CRLF endings with
  `od -c "QA Home - Bills - 2025.csv"` (look for `\r  \n` at each row end).
  Plain `file` can report only "CSV text". For the same file, `head -1` is
  `Date,Payee,Category,Amount (USD)`. Check that `grep -c 2025-` gives 7.
  `grep 2025-06-01` gives `2025-06-01,Costco,Groceries,-20.00`;
  `awk -F, 'NR>1{s+=$4} END{printf "%.2f\n", s}'` gives `1500.65`.
- **G-03** `[mac]` **Show in Finder.** Press "Show in Finder" on the notice. **Expect:** a
  Finder window with the CSV selected. "Dismiss" removes the notice.
- **G-04** **Notes, and the formula guard.** Add a bill: `1.00`, payee `=2+2`, Other, Dec
  30, 2025. "Export CSV", tick "Include notes". **Expect:** the preview gains a Note
  column and shows the payee as `'=2+2` with a warning about a leading apostrophe.
  Check dates and "Amount (USD)" are fully visible. Tick "Include tags" as well and
  check again. Untick tags. Save as `guard.csv` in `~/MoneyQA/files`.
  **Expect:** `grep "2+2" guard.csv` shows the cell beginning with an apostrophe; the
  Fiberlink row ends with `QA note`. Delete the `=2+2` bill.
- **G-05** `[mac]` **Replace a file.** Export the 2025 bills again under the name used in
  G-02. **Expect:** macOS asks whether to replace it; after Replace the notice appears
  again and the file is whole (8 lines).
- **G-06** **Not inside Money's own folders.** "Export CSV" › "Choose location" and pick
  `~/MoneyQA/data/Books` (⇧⌘G in the panel to type the path). **Expect:** Money refuses
  and asks for a location outside Books and the backup history.
  Verify no CSV was created there.
- **G-07** **Snapshots.** On Net worth choose File › Export CSV…. **Expect:** the dialog
  starts on Snapshots, preview "2 snapshots · 10 balances", columns Date, Account, Kind,
  Balance (USD), with Mortgage's Kind "Debt". Save as `snapshots.csv`. **Expect:** 11
  lines; one is `2026-02-01,Mortgage,Debt,199400.00`; the newest snapshot's rows come
  first.

### H. Projections

Press ⌘5. Leave "Today’s money" off until H-17. For H-06, H-12 and J-08, type
one character at a time. Check the preview, then leave the screen with the invalid
field still focused and come back. Repeat, quitting with ⌘Q while still in the field.
Reopen the book and check the saved value. For each field, also check that a valid
edit survives leaving or quitting, and that Esc discards an edit.

- **H-01** `[smoke]` **The screen.** **Expect:** views Scenarios, Regular investment,
  Goals; "3 scenarios"; a headline "Expected net worth in 2036"; Horizon 1Y, 5Y, 10Y
  (chosen), 20Y, 30Y, 40Y, Custom; "Starting from $126,901 on Feb 1, 2026"; a chart with
  one line each for Conservative, Expected and Optimistic, each named at its end;
  Milestones with columns 2027 and 2031; Assumptions for the scenario being edited, with a
  growth rate and a monthly amount for each asset and an interest rate and a payment for
  each liability. Notices about old balances and debts that never shrink are expected
  with these snapshots and the default scenarios.
- **H-02** **A flat scenario.** "New scenario", name `QA flat`. **Expect:** "4 scenarios"
  and QA flat chosen in "Scenario to edit". Set every asset's growth to `0` and monthly
  amount to `0`, and every liability's interest to `0` and payment to `0`.
  Values preview as you type. Return or leaving a field saves a valid edit.
  **Expect:** QA flat's milestones are `$126,901` in 2027 and in 2031, its net
  worth in 2036 is `$126,901`, and each account's "In 2036" equals its balance now.
- **H-03** **A monthly contribution.** Checking's monthly amount `100`. **Expect:**
  Checking "In 2036" `$18,201`; QA flat's net worth `$128,101` in 2027, `$132,901` in
  2031, `$138,901` in 2036.
- **H-04** **A loan payment.** Mortgage's payment `1000`. **Expect:** Mortgage "In 2036"
  `$79,400` and "Paid off Oct 2042"; QA flat's net worth `$140,101` in 2027 and
  `$258,901` in 2036.
- **H-05** **A liability stops at zero.** Mortgage's payment `20000`. **Expect:** "Paid
  off Dec 2026", "In 2036" `$0` (never negative), net worth in 2036 `$338,301`. Set the
  payment back to `1000`.
- **H-06** **Bad assumptions.** Replace Checking's growth with `abc`, then with `80`.
  **Expect:** an inline message for each. The first digit previews 8%. With both
  digits present the projection returns to `$258,901` in 2036 and the saved rate stays
  at `0`. Check Esc, navigation and reopening as above.
- **H-07** **Horizons.** Choose 1Y. **Expect:** the headline year is 2027 and QA flat is
  `$140,101`. Choose Custom and use + to step from 1 to 15 years. **Expect:** the year
  2041 and `$324,901`. Choose 40Y.
  **Expect:** the chart and table reach 2066 without overlapping labels. Back to 10Y.
- **H-08** **Year by year.** "Year by year". **Expect:** a table with a row per year from
  now to 2036 for the chosen scenario; QA flat rises by `$13,200` a year.
- **H-09** **Rename, duplicate, delete.** "Scenario actions": rename QA flat to `QA flat
  2` and back; duplicate it. **Expect:** "5 scenarios", the copy projecting the same
  figures. Delete the copy. **Expect:** it asks first ("Its line and every assumption set
  in it go…"); afterwards "4 scenarios".
- **H-10** **A regular investment.** View "Regular investment". Amount `1500`, How often
  Monthly, It goes in at "The beginning", Annual rate `10`, For `20` years, Compounding
  Yearly. **Expect:** the headline is `$1,085,980`, with `$360,000` paid in, 240 deposits
  and `$725,980` growth. The monthly equivalent is `$1,148,545`. The 5, 10, 15 and
  20-year figures are `$115,758`, `$302,186`, `$602,432`, `$1,085,980`. For 20 years
  expect `$858,990` at 8% and `$1,379,786` at 12%. The screen rounds to whole dollars.
  If accessible, the headline's full label includes `$1,085,980.09`.
- **H-11** **Monthly compounding.** Switch Compounding to Monthly. **Expect:** the
  headline becomes `$1,148,545` and the sentence gives the yearly answer,
  `$1,085,980`. Switch back to Yearly.
- **H-12** **Empty and invalid.** Clear the amount. **Expect:** an example. Restore
  `1500` and replace the rate with `80`. **Expect:** an inline message, the original
  10% calculation of `$1,085,980` and the original 10% rate after Esc, navigation
  and reopening.
- **H-13** **The net worth question.** View "Goals". **Expect:** "Net worth target" with a
  field holding `1,000,000` and a row per scenario: First reaches target, the amount at
  the horizon, Over or short. QA flat: "Not within 10 years", `$258,901`, "$741,099
  short". Type `130000`. **Expect:** QA flat first reaches it in May 2026, `$128,901`
  over.
- **H-14** **Add a goal.** "Add goal": Name `Emergency fund`, Target amount `10000`, no
  month, tick Checking. **Expect:** the form lists only asset accounts (no Mortgage, no
  Visa) and says "1 selected $6,200.75". Check the tick and selected row stand out in
  Light and Dark, including in H-16. "Save goal". Set "Scenario for account goals" to
  QA flat. **Expect:** Emergency fund: `62.0%`, balance `$6,200.75`, target `$10,000`, "No
  date", projected date Apr 2029.
- **H-15** **A target month.** Open the goal and "Edit goal"; press "Target month".
  **Expect:** a year stepper and twelve months, starting at Feb 2026, the snapshot
  month. Choose Dec 2028 and
  save. **Expect:** "by Dec 2028" and "$399 short in Dec" (or the same in other words);
  the projected date is still Apr 2029.
- **H-16** **A goal already reached.** Add a goal `Tiny`, target `5000`, on Checking.
  **Expect:** "Reached", `124.0%`, "$1,201 above target". Delete it. **Expect:** "Delete
  “Tiny”?" with Cancel the default; after "Delete goal" only Emergency fund is left.
- **H-17** **Today’s money.** View Scenarios, 10Y, QA flat chosen. Turn on "Today’s
  money". **Expect:** the headline gains "Today’s money", a button "3% a year"
  appears (its accessible name mentions inflation). QA flat reads `$192,646` in 2036,
  `$136,020` in 2027 and `$166,398` in 2031. A line gives the figure before inflation
  (`$258,901`). The assumptions' rates and payments are unchanged.
- **H-18** **The rate follows Retirement's.** On Retirement set Inflation to `2`; return
  to Projections. **Expect:** "2% a year" and a larger 2036 figure than in
  H-17. Set Retirement's inflation back to `3`. **Expect:** `$192,646` again.
- **H-19** **The book's own rate.** Press the inflation button. The field stays disabled
  until you choose "Other annual rate". Choose it, type `0`, Apply.
  **Expect:** every figure equals the future amount (`$258,901` in 2036). Type `25`.
  **Expect:** refused (0 to 20). Set `3` and Apply. Check the book now has
  its own 3% rate, independent of Retirement. Turn "Today’s money" off. **Expect:**
  `$258,901` in 2036.

### I. Pay

Press ⌘6.

- **I-01** `[smoke]` **A person.** **Expect:** "No pay yet" with "Add person". Add: Name `Alex`,
  Paid Monthly, Salary `100000`, Filing status "Not set", State "No state". **Expect:**
  "Alex’s take-home pay", `$8,333.33` with "Monthly · 12 paydays" ("Each payday"
  in the accessible name),
  take-home a year `$100,000.00`.
- **I-02** `[smoke]` **A payslip.** "Add line", using "Add another": `401(k)`, Before
  tax, A percentage, `5`; `Social Security`, Tax, A percentage, `6.2`; `Parking`, After
  tax, An amount each payday, `50`. **Expect:** Gross pay `$8,333.33` / `$100,000.00`;
  401(k) `−$416.67` / `−$5,000.00`; Taxable pay `$95,000.00`; Social Security
  `−$5,890.00` a year; Parking `−$50.00` / `−$600.00`; Take-home pay `$7,375.83` /
  `$88,510.00`. Above: Taxes `$5,890`, Deductions `$5,600`, take-home `88.5%`. Deductions
  are written with a minus in a muted colour, not red.
- **I-03** **What if.** Type `200000` in "Try another salary" (accessible name "What if
  my salary were"). **Expect:** `$14,801.67` take-home per payday and `$177,620` a year.
  That total includes the unchanged `$600` for Parking, which has no separate row
  in this comparison. Clear the field.
- **I-04** **Federal income tax from the tables.** "Edit Alex": Filing status Single,
  State Texas. **Expect:** the form says income tax will be worked out, and that a line
  typed by hand for the same tax still counts. After saving, expect "Single · Texas"
  ("Filing as" in the accessible name),
  a row "Federal income tax" marked with the table year, which nobody typed and which
  can't be edited as a line; no state row, and the note "Texas has no income tax on wages,
  so Money works out no state line." If the year in the toolbar ("<year> estimate") is
  2026: federal tax `−$12,070.00` (`$16,100` deducted, on hover or in How it works)
  and take-home `$76,440.00`. If it is 2027: `−$11,789.50` and `$76,720.50`.
- **I-05** **State income tax.** "Edit Alex": State Pennsylvania. **Expect:** a row
  "Pennsylvania income tax" of `−$2,916.50` a year from the 2026 table (in 2027 the page
  says the 2026 table stood in), and take-home `$73,523.50` (2026) or `$73,804.00` (2027).
- **I-06** **A state without a filing status.** "Edit Alex": Filing status "Not set",
  keeping Pennsylvania. **Expect:** the form says nothing is worked out without a filing
  status; after saving, no worked-out rows, take-home `$88,510.00`, and a note under the
  payslip directing you to "Edit Alex". Set Single again. **Expect:** I-05's figures.
- **I-07** **A bonus.** "Add bonus": `Annual bonus`, A percentage of salary, `10`, Every
  year, Withheld `22`. **Expect:** before `$10,000.00`, after `$7,800.00`; the take-home
  for a year now includes it, a payday's doesn't.
- **I-08** **Coming years.** Open "Raises". In the same edit, change the usual raise
  from `0` to `3`%, enter `0` for next year and leave the others blank ("Use usual").
  Save and reopen the book. **Expect:** this year ("now") plus five coming years,
  `$100,000` next year, `$103,000` the year after. The note below the table identifies
  the years that use earlier tax tables. Clear next year's `0`, save and reopen.
  **Expect:** "Use usual" for that year and a salary of `$103,000`.
- **I-09** **A household.** "Add person": `Sam`, Every two weeks, `52000`. **Expect:** a
  Person switch (Alex, Sam). Sam has `$2,000.00` per payday, 26 paydays a year. The
  household total equals the two take-homes added.
- **I-10** **Change a salary.** On Sam, "Change salary", enter `54600` from today.
  **Expect:** a warning names `$52,000.00` and today's date, and the button says
  "Replace salary". Change the date to yesterday. **Expect:** the warning clears and
  "Save salary" adds a separate entry. Then change today's salary to `54600` and
  accept "Replace salary". Reopen. **Expect:** one salary for today, yesterday's
  entry retained, `$2,100.00` each payday.
- **I-11** **Fill income from Pay.** Press ⌘I. **Expect:** Cash flow opens "Add income"
  with one chip per person showing their name and take-home per payday ("Fill income"
  in the accessible name). Check the figures against Pay and press Alex's chip.
  **Expect:** Amount and Source ("Alex") are filled and can be edited. Cancel.
  **Expect:** the Income list for 2026 still has 3 entries.
- **I-12** **Delete a person.** On Sam, delete the person. **Expect:** "Delete Sam's
  pay?" with Cancel the default; after "Delete person" only Alex is left and the
  household total and the Person switch are gone.
- **I-13** **What it says about itself.** Read the page's closing text ("How it works").
  **Expect:** it says the figures are an estimate and not tax advice, and what the tables
  do and don't cover, including the federal standard deduction, state-specific
  deductions or credits, and the exclusion of dependents and local taxes.

### J. Retirement

Press ⌘7.

- **J-01** **Three things.** **Expect:** "Tell it three things" and fields Your age,
  Retire at, Monthly spending, Inflation (`3`), Plan to age (`95`), Before retirement
  (Expected), After retirement (`4`), tax rates Income (`22`) and Capital gains (`15`).
  The grey examples for the three inputs are placeholders. Type age `40`, retire at
  `65`, monthly spending `4000`. **Expect:** an answer appears,
  saying either that the savings last to 95 or the age at which they run out, with the
  earliest age that works, and "The 4% rule suggests $1,200,000."
- **J-02** **What counts.** **Expect:** "What counts toward retirement" lists Checking and
  Brokerage ticked, House unticked, and no Mortgage or Visa; each ticked account has how it
  is taxed (Taxed on gains, Taxed as income, Not taxed) marked "a guess"; "Counted toward
  retirement" `$27,201`. At minimum width, including Largest text, balances align
  beside account names with the tax choices below. Tick House. **Expect:** `$327,201`. Untick it.
- **J-03** **The answer follows the inputs.** Set monthly spending to `100`. **Expect:**
  "Your savings last to age 95" and the 4% rule suggests `$30,000`. Set it to `20000`.
  **Expect:** the savings run out, with the age, and `$6,000,000`. Set `4000`.
- **J-04** **Nothing to test.** Set Retire at `95`. **Expect:** "Nothing to test" (no
  retired year before 95), not "on track". Set `65`.
- **J-05** **Other income.** "Add income": `Pension`, `850` a month, from age `65`, taxed
  as income. **Expect:** "Pension" with "from 65, for life · taxed as income" and
  `$850.00 a month` on the right. The answer improves or stays the same. Open it
  and remove it.
- **J-06** **A partner.** "Add partner": age `38`, retire at `65`. **Expect:** a second
  set of ages. The household is retired once both are. With both aged `60` and
  monthly spending `1`, try retirement ages `65` and `62`. **Expect:** "Try 63 & 60"
  sets both ages. Reverse the request to `62` and `65` and check "Try 60 & 63".
  Remove the partner and restore age `40`, retirement age `65` and spending `4000`.
- **J-07** **Scenarios and years.** Open "Before retirement". **Expect:** the four
  scenarios, QA flat among them. Choose it. **Expect:** the figures change. Choose
  Expected. "Year by year" shows ages 40 through 94. The last row's closing
  balance is the balance at 95.
- **J-08** **Bad input.** Replace Your age with `abc`, then with `200`. **Expect:**
  inline messages and a notice that the calculation uses saved values. The preview
  returns to the age-40 answer when the last digit makes the entry invalid. Check
  Esc, navigation and reopening as in H-06. Your age stays `40`.
- **J-09** **What it assumes.** Read "What this assumes". **Expect:** it lists the growth,
  the order money is spent in, that Retirement doesn't use Pay's tax tables, and "This is
  an estimate to think with, not financial or tax advice."

### K. Overview

Press ⌘1.

- **K-01** `[smoke]` **The figures.** **Expect:** net worth `$126,901`, an upward arrow and `$3,401 (2.8%)`
  since Jan 1, 2026 ("Up" in the accessible name), "As of Feb 1"; assets and liabilities each with a bar of what they
  are made of; tiles for this year's spending and utilities against last year's; a 10-year
  projection under the Expected scenario ("10-year projection" for older balances); the net-worth chart; "Biggest changes"
  since Jan 1 with Checking `+$1,200.75` first, then Brokerage `+$1,000.00`, then Mortgage
  and Visa at `+$600.00` each (a debt falling is written as a gain); "Latest bills" with
  the newest bills.
- **K-02** **Every block links.** Click, in turn (returning with ⌘1): the net worth block,
  the spending tile, the 10-year tile, "All accounts", "All bills". **Expect:** Net worth,
  Expenses, Projections, Net worth, Expenses.
- **K-03** **By place.** In "Biggest changes" switch to by place. **Expect:** lines for
  First Bank (its asset side `+$1,200.75`, and its debt side separately, marked as owed),
  Fidelity `+$1,000.00` and No place · Amount owed `+$600.00` for Visa. A flat
  balance such as House is omitted. Assets and debts at one place are never netted.
- **K-04** **This month.** Add income `1000`, source `Side job`, today; add a bill `150`,
  choose Groceries manually, payee `Costco`, today. On the Overview find the section headed with this
  month's name and "through" today. **Expect:** a budget row for Groceries, `$50.00` over
  (`$150.00` spent of `$100`); a cash flow row with this month's savings rate, equal to
  Cash flow's row for this month; a goal row for Emergency fund (`$6,201` of `$10,000`,
  `62.0%`, with `$6,200.75` in the accessible name); no row for anything that doesn't apply; nothing from Pay anywhere on the
  Overview.
- **K-05** **Its rows open what they name.** Click the budget row, then (⌘1) the cash flow
  row, then (⌘1) the goal row. **Expect:** Budgets on this month; Cash flow's detail for
  this month; the goal. Close each.

### L. Settings

Press ⌘, to open Settings. For L-02, R-04 and R-07, record the Mac’s Keyboard navigation
setting. Test with it on and off where authorised, restoring the original setting.
If only one setting is available, record the other as untested. Keep the pointer away
from menus when checking keyboard focus, then repeat with a resting pointer.

- **L-01** `[smoke]` **The page.** **Expect:** "This book": Name with "Rename", Colour,
  Icon, Currency ("USD $", with "Amounts look like $1,234.56 and −$1,234.56."), Password
  ("None: the file isn't encrypted." and "Set password"), Prices (a switch, off), File
  (the path of `QA Home.json` under `~/MoneyQA/data/Books`, its size and when it last
  changed, "Show in Finder", "Export a copy", "Export CSV"), Backups. "All books": QA
  Home (marked as open) and QA Kid, each with file, size, last changed, "Rename",
  "Delete", and "Open" on the one that isn't open; "New book"; the Books folder's path.
  "This Mac": Appearance (Auto, Light, Dark), Text size (a slider at "Default"), "Ask for
  a book's password again" ("After 12 hours"), Backups, Log file with "Show in Finder" and
  "Copy log".
- **L-02** **Explanations behind an "i".** Click the "i" beside Password, Prices, the
  Books folder and the time-to-lock, one at a time. **Expect:** each opens a short note
  beside it (the Prices one names Yahoo Finance and CoinGecko and what is sent); Esc
  closes it. With Keyboard navigation on, Tab reaches an “i”, Space opens its help and
  Esc closes it. With navigation off, record which controls Tab visits. It may stay in
  the sidebar and skip buttons.
- **L-03** **Currency.** Open the Currency list. **Expect:** thirty rows of the form
  `CODE symbol` in code order, opened with USD in view. Choose `EUR €`. **Expect:** the
  example reads "Amounts look like €1,234.56 and −€1,234.56."; the Overview's net worth is
  `€126,901`; the switcher no longer shows a line adding QA Home and QA Kid (different
  currencies). Open the list again, type `us` and press Return. **Expect:** "USD $", `$`
  everywhere, and the adding-up line is back.
- **L-04** `[mac]` **Appearance.** Choose Dark. **Expect:** at once the whole window is
  dark, the title bar area and the traffic lights' surround included, and a menu or
  popover opened inside Money is dark too. Choose Light. **Expect:** Money’s window and
  its popovers are light. Native menu-bar menus can follow macOS instead. Choose Auto.
  **Expect:** Money matches the system’s appearance.
- **L-05** `[mac]` **Text size.** Drag the Text size slider to "Largest". **Expect:** only
  the knob moves while dragging; on release the whole interface is larger (sidebar,
  toolbar, text, figures alike), nothing overlaps or is cut off, and the window can no
  longer be made smaller than about 1075 × 700. Focus the slider and press ← four times.
  **Expect:** each press applies one step at once, ending at "Smallest", where the window
  shrinks to about 860 × 560 and still lays out. Set "Default".
- **L-06** `[mac]` **Text size at the next launch.** Set "Large", quit (⌘Q), `money_open`.
  **Expect:** Money opens at Large, and the traffic lights are vertically centred in the
  toolbar band, level with the toolbar's title. Set "Default", quit and reopen.
  **Expect:** the same alignment at Default.
- **L-07** `[mac]` **The log file.** **Expect:** the Log file line shows
  `~/MoneyQA/data/Logs/Money.log`. The tilde means your home folder, as it does for
  the File and Books folder paths. Press "Show in Finder". **Expect:** Finder
  opens with `Money.log` selected. Press "Copy log", then run `pbpaste | tail -3`.
  **Expect:** recent log lines, each starting with a date and time.
- **L-08** `[mac]` **Show the book's file.** This book › File › "Show in Finder".
  **Expect:** Finder opens `~/MoneyQA/data/Books` with `QA Home.json` selected.
- **L-09** **Open from the list.** All books › "Open" beside QA Kid. **Expect:** QA Kid
  opens (violet, piggy bank). Switch back to QA Home.
- **L-10** **Time-to-lock choices.** Open "Ask for a book's password again". **Expect:**
  Every time the app opens; After 15 minutes; After 1 hour; After 4 hours; After 12 hours;
  After 1 day; After 1 week. At a short window height, scroll to the bottom and
  check the final choice can be read and selected. Leave “After 12 hours”.
- **L-11** **This Mac's settings survive quitting.** Choose an appearance opposite to the
  Mac’s current one, quit and reopen. **Expect:** the chosen appearance from the first
  frame. Use a recording to check for a flash of the system theme. Set Auto.

### M. Book files: export, import, delete

- **M-01** `[smoke]` `[mac]` **Export a copy.** Settings › This book › "Export a copy".
  **Expect:** the Mac's save panel. Save as `QA Export.json` in `~/MoneyQA/files`. **Expect:** the file
  exists, `head -3` shows `"version": 2`, and `grep -c '"Checking"'` is at least 1. Run
  `shasum ~/MoneyQA/files/"QA Export.json"` and keep the result.
- **M-02** **Not into the Books folder.** "Export a copy" again, choosing
  `~/MoneyQA/data/Books` (⇧⌘G) and the name `Sneaky.json`. **Expect:** refused, with
  "Choose a place outside Money’s Books folder and its backup history."; no `Sneaky.json`
  in Books; no book called Sneaky in the switcher.
- **M-03** `[smoke]` `[mac]` **Import.** File › Import a Money File…. **Expect:** the Mac's
  open panel. Choose `~/MoneyQA/files/QA Export.json`. **Expect:** one preview, "Import a
  Money file": the file's name, folder and size; a blue tile with the house; "Will be
  imported as" "QA Export"; "A Money file, last saved <today>"; a line with 5 accounts, 2
  snapshots (Jan 2026 to Feb 2026), its bills and net worth `$126,901`; "Choose another";
  one "Import" button; nothing asked about name, colour or icon. Press "Import".
  **Expect:** the book QA Export exists and opens with QA Home's data; its Prices switch
  is off; `shasum` of the source file is unchanged.
- **M-04** **A taken name is numbered.** `cp ~/MoneyQA/files/"QA Export.json"
  ~/MoneyQA/files/"QA Home.json"`, then import that file. **Expect:** "Will be imported
  as" "QA Home 2", with a line saying there is already a book called QA Home. Press
  Cancel. **Expect:** no new book.
- **M-05** **Not a Money file.** `echo '{"a":1}' > ~/MoneyQA/files/other.json` and import
  it. **Expect:** "This isn't a Money file", saying no book was created and the other
  books are untouched; "Import" is off; "Choose another" opens the panel again. Cancel.
- **M-06** `[mac]` **Delete a book that isn't open.** Switch to QA Home. Settings › All
  books › “Delete” beside QA Export. With no backups, check only the Trash is offered
  for recovery. Press “Move QA Export to Trash”. **Expect:** it leaves the
  list and the switcher at once, with no error banner; QA Home stays open;
  `money_books` has no `QA Export.json`; the Trash holds it.
- **M-07** `[mac]` **Delete the open book.** Import `QA Export.json` again, make sure QA
  Export is the open book, and delete it from Settings. **Expect:** the dialog's Goes and
  Stays lists are right (QA Home and QA Kid stay). Check the recovery advice matches
  the copies that exist. Another book opens at once after the move, without an error
  banner. Finder can add a timestamp to the second trashed copy. Switch to QA Home.

### N. Passwords, locking, Touch ID

- **N-01** `[smoke]` **A book with a password.** New book…: `QA Vault`, Amber, Briefcase,
  Password `tulip-anchor-58`. **Expect:** the second field and the "A forgotten password
  cannot be recovered…" warning appear. Type `tulip-anchor-59` in "The same again" and
  press "Create book". **Expect:** a message that they don't match; no book. Correct it
  and create.
- **N-02** `[mac]` **The Touch ID offer, once.** Straight after N-01. **Expect:** on a Mac
  with Touch ID, a dialog "Use Touch ID to unlock “QA Vault” on this Mac?" with "Not now"
  and "Use Touch ID"; press "Not now". On a Mac without Touch ID: no offer, and Settings ›
  This book says "Touch ID isn't available on this Mac." Either way QA Vault is open and
  empty. Record `mac.touch_id` for the report.
- **N-03** `[smoke]` **The file is encrypted.** In QA Vault add an account `Secret Stash`,
  Cash, balance `999`. Wait 3 seconds. In `~/MoneyQA/data/Books`:
  `grep -c money_encrypted "QA Vault.json"` and `grep -c -e "Secret Stash" -e '"accounts"'
  "QA Vault.json"`. **Expect:** at least 1, and 0.
- **N-04** **Settings for an encrypted book.** **Expect:** Password reads "Encrypted.
  Unlocked until <a time about 12 hours on> if left idle." with "Change password", "Remove
  password", "Lock now" and a switch "Unlock with Touch ID" (off, or the not-available
  line).
- **N-05** `[smoke]` **Lock now.** Press "Lock now". **Expect:** the lock screen: an amber
  tile with the briefcase, "QA Vault", "Locked", "This book is encrypted. Enter its
  password to open it.", a password field with the cursor in it, "Unlock", and the
  forgotten-password warning. Nothing of the book shows anywhere (no Secret Stash, no
  $999). A sidebar click can select the screen you’ll see after unlocking. No shortcut
  or selection should reveal book contents or open an entry form while locked.
  After unlocking (N-07), press ⇧⌘L: it locks the same way. In QA Home, which has no
  password, ⇧⌘L does nothing.
- **N-06** **A wrong password.** Type `nope`, Return. **Expect:** "That isn't this book's
  password." under the field; still locked; `money_books` shows `QA Vault.json` as it was
  and no `.corrupt-` file.
- **N-07** `[smoke]` **The right one.** Type `tulip-anchor-58`, Return. **Expect:** the book opens
  on Secret Stash, net worth `$999`, and no Touch ID offer appears this time (N-02 was the
  only one).
- **N-08** **A locked book among the others.** "Lock now", then choose QA Home in the
  switcher. **Expect:** QA Home opens. The switcher shows QA Vault as "Locked" on its own
  amber briefcase tile with no figure, and the adding-up line doesn't count it. Settings ›
  All books shows QA Vault "Locked" with "Open"; pressing it shows the lock screen. Unlock
  it.
- **N-09** `[mac]` **Unlocked through a quit.** With QA Vault open and unlocked, quit and
  `money_open`. **Expect:** QA Vault opens without asking for its password. (If macOS asks
  for the login keychain password instead, press Deny: then the lock screen is the right
  result. Record that under `observations`.) On success, `money_log | grep -i keychain`
  includes one “opened a book with its remembered unlock” for this open. Switch to QA
  Home, quit and reopen. Before selecting QA Vault, check for “Protected” and no balance
  in both lists. Open QA Vault within the remaining time. A remembered unlock works
  without a prompt when the Keychain permits it. Record any system prompt separately.
- **N-10** `[mac]` **"Every time the app opens".** Settings › This Mac: choose "Every time
  the app opens". Quit and reopen. **Expect:** the lock screen. Unlock. There
  is no inactivity deadline. Continue directly to N-11 or restore "After 12 hours".
- **N-11** `[slow]` **The time runs out after inactivity.** Starting with N-10’s unlocked
  book, choose "After 15 minutes". Check that the deadline appears immediately. At
  minute 14 navigate to a different screen. The book must still be open at minute 16.
  Leave it alone apart from moving the pointer. It should lock at minute 29. Unlock and
  choose “After 12 hours”. Check Settings immediately moves the deadline later.
  Record the times. Keep the Mac awake and unlocked during this test. Skip in a short pass.
- **N-12** **Change the password.** "Change password": current `wrong`, new
  `harbor-lantern-73` twice. **Expect:** "That isn't this book's password." and nothing
  changed. Now with the right current password. **Expect:** changed, the dialog having
  warned that earlier copies keep the old password. "Lock now": `tulip-anchor-58` is
  refused, `harbor-lantern-73` opens it. No Touch ID offer appears.
- **N-13** `[mac]` **An export stays encrypted, and imports with its password.** "Export a
  copy" as `QA Vault copy.json` in `~/MoneyQA/files`. **Expect:**
  `grep -c money_encrypted` is 1 and `grep -c "Secret Stash"` is 0. Import that file.
  **Expect:** the preview shows the amber briefcase tile and the name "QA Vault copy" but
  asks for the file's password before showing what it holds; a wrong password is said
  under the field; with `harbor-lantern-73` the preview shows 1 account and net worth
  `$999` and says the new book keeps the password. Import. **Expect:** QA Vault copy
  exists and its file is encrypted. Delete QA Vault copy (Move to Trash) and return to QA
  Vault.
- **N-14** **Remove the password.** "Remove password" with the current password.
  **Expect:** a warning that the file will no longer be encrypted; afterwards Settings
  says "None: the file isn't encrypted." and `grep -c "Secret Stash" "QA Vault.json"` is
  at least 1.
- **N-15** **Set a password again and check readable copies.** Set `tulip-anchor-58`
  twice on QA Vault. Repeat the file checks in N-03. The N-02 offer stays gone.
  A daily copy from earlier today may already be encrypted. Test the readable-copy
  decision separately on a fresh plain book named `QA Readable`. Add an account,
  wait for the save and verify a **Readable** row in that book’s backup history.
  Set `lotus-river-26` twice. **Expect:** “Remove 1 readable backup?” explains that an
  earlier copy can still be read. Press Return to keep it. If this new book offers
  Touch ID, choose “Not now”. Confirm the readable copy is still listed. Change
  the password to `lotus-river-27`, choose Remove this time, and check that the local readable copy
  is gone. Delete only the disposable QA Readable book and return to QA Vault.
- **N-16** `[mac]` `[human]` **Turning Touch ID on asks for a fingerprint.** A person
  at the Mac must inspect the system sheet and use its Cancel button. If they cannot,
  mark this check blocked. A log entry alone cannot confirm what the sheet showed.
  Switch on "Unlock with Touch ID". **Expect:** the system's
  Touch ID sheet, naming Money, with a clean "M" badge (not coloured noise). Press Cancel
  on the sheet. **Expect:** the switch stays off and a notice above the page says why.
- **N-17** `[mac]` `[human]` **Touch ID end to end.** (Needs an enrolled finger; otherwise
  blocked.) Switch it on and give the fingerprint. **Expect:** the switch is on. "Lock
  now". **Expect:** the lock screen offers "Unlock with Touch ID"; pressing it shows the
  sheet, and a fingerprint opens the book; the switch is still on. Set "Every time the app
  opens", quit, reopen. **Expect:** the sheet comes up by itself, without a press;
  cancelling it leaves the lock screen with a note and the password field, and nothing
  asks again by itself. Unlock and set "After 12 hours". With Money running, lock the
  Mac, return and verify the book is locked until you explicitly unlock it. Repeat for
  sleep and wake with another protected book left in the background. Check both books
  ask again, Touch ID is still on, Cancel allows password entry, and the last saved
  edits survived. Switch Touch ID off.
- **N-18** **Nothing secret in the log.** `grep -c -e tulip-anchor -e harbor-lantern
  -e "Secret Stash" ~/MoneyQA/data/Logs/*.log`. **Expect:** 0 for every file.
- **N-19** **The lock screen in the dark.** Set Appearance Dark, "Lock now". **Expect:**
  the lock screen is dark and readable, the field and button visible. Unlock; set Auto.

### O. Backups

QA Home has been changed today, so Money has kept the version it replaced.

- **O-01** `[smoke]` **The Backups page.** Switch to QA Home. Settings › This book ›
  Backups. **Expect:** "Most recent copy today at <time>" and "View backups". Press it.
  **Expect:** a page "Backups" under Settings (Settings stays selected in the sidebar)
  with a back button to Settings; "Where backups go": "On this Mac", "Always on", "One
  copy a day for 30 days, then one a month for a year."; "Another folder": "No folder
  chosen" and "Choose folder"; "History on this Mac" with Books / Deleted books, a book
  picker on QA Home, and a table (Backup date, Time, Kept as, File, Size) with one row:
  today, "Daily", "Readable", and "Restore".
- **O-02** **On disk.** Run `money_backups`. **Expect:** exactly one copy of QA Home,
  `…/Backups/QA Home/<YYYY-MM-DD HHMMSS>/QA Home.json`, dated today, however many edits
  were made (one copy a day); copies of QA Kid under `Backups/QA Kid/` and nothing called
  `Backups/QA Child`; `Backups/catalog.json` exists.
- **O-03** `[mac]` **Show in Finder.** Press the page's "Show in Finder" for QA Home.
  **Expect:** Finder reveals QA Home’s history folder, for example by selecting
  `QA Home` in the Backups folder.
- **O-04** `[smoke]` **Restore is import.** Note `shasum ~/MoneyQA/data/Books/"QA
  Home.json"`. Press "Restore" on QA Home's copy. **Expect:** the import preview on that
  copy, “Will be imported as” “QA Home 2”, a note explaining the number, what
  the copy holds (it is this morning's version, from before the first change: an empty
  book), and a line saying Money creates `QA Home 2.json` and that QA Home and the backup
  stay unchanged. Press "Import". **Expect:** QA Home 2 exists; QA Home's `shasum` is the
  same; the copy is still listed.
- **O-05** `[mac]` **Choose an extra folder.** Backups page › "Choose folder". **Expect:**
  the Mac's folder panel. Choose `~/MoneyQA/extra`. **Expect:** "Copy backups to this
  folder?" naming the folder, explaining who can read the copies with and without a
  password and that Money only writes files; "Choose another", Cancel, "Start copying".
  Press "Start copying". **Expect:** "Another folder" shows the path (it may say "Checking
  folder…" for a moment) with "Change" and "Stop";
  `find ~/MoneyQA/extra -name '*.json'` finds nothing (earlier history is not copied).
- **O-06** **New backups are copied.** In QA Home 2 add an account `First edit`. Wait 5
  seconds. **Expect:** `find ~/MoneyQA/extra -name '*.json'` shows
  `extra/QA Home 2/<stamp>/QA Home 2.json`; the page says "Last copied today at <time>".
- **O-07** **Folders that can't be chosen.** "Change" and choose `~/MoneyQA/data/Books`.
  **Expect:** refused with a reason; the extra folder is still `~/MoneyQA/extra`.
- **O-08** **The folder goes away.** `mv ~/MoneyQA/extra ~/MoneyQA/extra-away`. Open the
  Backups page again. **Expect:** it says the folder is unavailable, with "Try again", and
  when it last copied. In QA Home 2, Settings › "Set password": `lotus-river-26` twice.
  **Expect:** the password is set without delay or error (a missing folder never holds a
  save up), and the question "Remove <n> readable backups?" appears, where n is the number
  of "Readable" rows QA Home 2 has on the Backups page. Press Return (Keep backups).
  Choose “Not now” if this book offers Touch ID. Setting a password does not create
  a second daily copy when today’s first copy already exists.
- **O-09** **It comes back.** While the folder is still disconnected, make a fresh
  plain book `QA Queue`. Add an account to trigger its first backup of the day. Check
  `money_backups` for the local copy and `~/MoneyQA/data/Backups/catalog.json` for its
  path under `extra.pending`. Verify the extra copy is absent in `extra-away`. Run
  `mv ~/MoneyQA/extra-away ~/MoneyQA/extra` and press “Try again” on the Backups page.
  **Expect:** `extra/QA Queue/<stamp>/QA Queue.json` matches the local copy byte for
  byte, the pending entry is gone, and the page shows when it copied. QA Home 2
  still has just one daily copy. Delete the disposable QA Queue book and return to
  QA Home 2.
- **O-10** **Remove the readable copies.** In QA Home 2, "Change password" from
  `lotus-river-26` to `lotus-river-27`. **Expect:** the question again, now also saying
  Money won't remove the files in the extra folder, with a button to show that folder in
  Finder. Press “Remove <n> backups”. **Expect:** no readable local copy remains.
  Any remaining copies are encrypted. If the last copy was removed, check for “No
  backups” in Settings and on the Backups page, without a first-save explanation.
  The extra copies remain. Settings lists how many readable backups were removed.
- **O-11** **Stop copying.** Backups page › "Stop". **Expect:** "Stop copying backups to
  extra?" saying the history on this Mac stays on and the files already there are left.
  "Stop copying". **Expect:** "No folder chosen"; `~/MoneyQA/extra` still holds its files.
- **O-12** `[mac]` **A deleted book's copies.** If O-10 left no copies, open the Delete
  dialog for QA Home 2. Confirm it offers recovery from Trash only, then cancel.
  Make a fresh edit in QA Home 2 and verify an encrypted local backup is listed before
  testing retention. Delete QA Home 2 (Settings › All books).
  **Expect:** the dialog says how many backups of it stay on this Mac and until when (60
  days from today). After the move: Backups page › "Deleted books" lists QA Home 2, "was
  deleted on <today>", kept "for 60 days, until <today + 60 days>", its rows each with
  "Restore". Press one. **Expect:** it asks for the password the book had when that copy
  was made. Cancel.
- **O-13** `[mac]` **No book left: restore from the first-launch screen.** Quit.
  `money_open data-first`; in QA First add an account `Kept`, wait 3 seconds, then delete
  QA First (Move to Trash). **Expect:** the first-launch screen now also offers "Restore a
  backup" and says until when QA First's backups are available. Press it. **Expect:**
  “Restore a backup” listing QA First’s copy. Press “Restore”. The preview should
  say the backup stays unchanged without claiming the deleted original still exists.
  Press “Import”. **Expect:** QA First
  is back as a book (as it was before the first change of today, so without the account
  `Kept`). Quit; `money_open`.
- **O-14** **A renamed book keeps its history.** In the main folder rename QA Kid to
  `QA Junior`. **Expect:** `ls ~/MoneyQA/data/Backups` shows `QA Junior` and no `QA Kid`;
  the Backups page lists QA Junior with the copies QA Kid had. Rename it back to `QA Kid`.
  **Expect:** the folder is `QA Kid` again, with the same copies. Before opening QA
  Vault after relaunch, check both lists show “Protected” if a remembered unlock may
  be available. A confirmed lock reads “Locked”. Neither state exposes a balance.

### P. Keeping a book from being lost

- **P-01** `[smoke]` **Quit and reopen.** In QA Home go to Projections, hide the sidebar,
  move and resize the window, then ⌘Q and `money_open`. **Expect:** the same book, on
  Projections, sidebar hidden, the window where and as large as it was; net worth still
  `$126,901`. Show the sidebar and select 2025 in Expenses. The headline rounds to
  `$1,501`, and the Payees total is `$1,500.65`.
- **P-02** `[smoke]` **An edit made just before quitting.** Add a bill `2.22`, payee
  `Quit test`, Other, today, and press ⌘Q within a second of saving it. Reopen.
  **Expect:** the bill is there.
- **P-03** **A crash loses nothing saved.** Add a bill `3.33`, payee `Kill test`, Other,
  today. Wait 5 seconds. Identify the PID of this run’s disposable QA instance.
  Only if you can identify it unambiguously, run `kill -9 <QA PID>`, substituting
  that PID, then `money_open`. Otherwise mark this step blocked. **Expect:** Money
  opens normally with no alert about another copy; the bill is there;
  `ls -a ~/MoneyQA/data/Books | grep -c tmp` is 0. Delete both test bills.
- **P-04** **Closing the window quits.** Press ⌘W (or the red button). **Expect:**
  `money_running` says "not running" within a few seconds. Reopen: nothing is lost.
- **P-05** `[smoke]` `[mac]` **One copy per data folder.** With Money open on `data`, run
  `money_open` again. **Expect:** an alert "Money is already open" / "Use the other Money
  window to open your books." with OK; after OK the second copy is gone and the first is
  untouched and still usable.
- **P-06** **Two folders, two copies.** With Money open on `data`, run `money_open
  data-first`. **Expect:** a second window opens on QA First with no alert, and edits in
  one don't appear in the other. The windows can open on top of each other. Move
  one aside and confirm each window’s book before editing. Quit the `data-first` one.
- **P-07** **Fixtures for the next checks.** Quit Money. Run:

  ```sh
  mkdir -p ~/MoneyQA/data-guard/Books && cd ~/MoneyQA/data-guard/Books
  cp ~/MoneyQA/data/Books/"QA Kid.json" Good.json
  printf '{ not json' > Broken.json
  sed 's/^  "level": [0-9]*,/  "level": 99, "future_field": "keep me",/' Good.json > Newer.json
  sed 's/^  "version": 2,/  "version": 3,/' Good.json > Future.json
  cp Good.json "Rescued.json.corrupt-20261201-101010"
  grep -c '"level": 99' Newer.json; grep -c '"version": 3' Future.json
  shasum Newer.json Future.json > ~/MoneyQA/files/guard.sums; cd
  mkdir -p ~/MoneyQA/data-migrate && cp ~/MoneyQA/data/Books/"QA Kid.json" ~/MoneyQA/data-migrate/money.json
  ```

  **Expect:** the two `grep -c` lines print 1 and 1. (If not, the file's layout isn't what
  this document assumes: mark P-08 to P-12 blocked and say so.)
- **P-08** **A book set aside by an older Money is put back.** `money_open data-guard`.
  Read any notice above the screen. If Future opens first, check the switcher shows
  “Unavailable” instead of a zero balance and excludes it from the total. Repeat this
  with Future open in P-11. Choose Good. **Expect:** a notice said "Put Rescued.json
  back in Books."; the switcher lists Rescued, and it opens with QA Kid's data;
  `ls ~/MoneyQA/data-guard/Books` shows `Rescued.json` and no `Rescued.json.corrupt-…`.
- **P-09** **A damaged file is kept, never written over.** Money meets Broken either as it
  starts or when you press "Open" beside it in Settings › All books (where, until then, it
  is listed as a book that can't be read). **Expect:** Money says it couldn't read Broken
  and that the file was kept aside under a new name. No empty replacement appears.
  Check neither an unreadable book nor an unavailable figure contributes to the total.
  In the fixture’s Books folder, `ls` shows `Broken.json.corrupt-<date-time>` whose content is
  still `{ not json` (`cat` it), and no `Broken.json`.
- **P-10** `[mac]` **A book from a newer Money: read-only.** Open Newer. **Expect:** it
  opens with QA Kid's data and a line above every screen: "This book was saved by a newer
  Money. You can look at it, but you can’t make changes." with "Export a copy". The
  toolbar has no add buttons; ⌘N and ⌘U open no form; Settings can still be read. Browse
  three screens. In Settings › All books rename Newer to `QA Renamed`. Check the
  renamed file’s checksum matches Newer.json’s recorded sum and `future_field` is
  present. Rename it back. File management is available while content edits stay
  disabled. Switch to Good. From `~/MoneyQA/data-guard/Books` run
  `shasum -c ~/MoneyQA/files/guard.sums`. **Expect:** Newer.json is OK.
- **P-11** `[mac]` **A book this Money can't read at all.** Open Future. **Expect:** a
  page headed with the book's name and "Saved by a newer Money": "Open this book in a
  newer Money to see all its data.", "Money hasn’t changed its file.", and "Export a
  copy". Press it and save as `Future copy.json` in `~/MoneyQA/files`. **Expect:**
  `shasum` of the copy equals Future.json's; `Future.json` is still in Books under its own
  name (not set aside); `shasum -c` says OK. Quit.
- **P-12** **The old single file becomes a book.** `money_open data-migrate`. **Expect:**
  a book called Home opens with QA Kid’s data. Go to Overview to find “Your money is now
  a book called ‘Home’” with “Rename”, “New book” and × (accessible name “Dismiss”).
  `ls ~/MoneyQA/data-migrate` shows `Books/` and `money.json.before-books` and no
  `money.json`; `Books/Home.json` exists. Press "Dismiss", quit, reopen the same folder.
  **Expect:** no migration note on Overview. Quit and run `money_open`.

### Q. Prices

`[net]` for all but Q-01. If the Mac has no internet, mark Q-02 to Q-07 blocked.

- **Q-01** `[smoke]` **Off until turned on.** In QA Home. **Expect:** Settings › Prices is
  off, and neither Net worth nor Brokerage's page has a "Refresh prices" button.
- **Q-02** **Turn it on.** Switch Prices on. **Expect:** no dialog; Net worth and
  Brokerage's page now have "Refresh prices"; Mortgage's page doesn't.
- **Q-03** **Things to price.** On Brokerage add a Ticker holding `ZZQAX`, 1 share, value
  `10`. Add an account `Coins`, Crypto, Held at `Ledger`, no balance, and on it a Crypto
  holding: Bitcoin, `0.5`. Add an account `Bullion`, Other asset, no balance, and on it a
  Metal holding: Gold, `1`, Troy ounces. **Expect:** the coin is chosen from a list (rows
  like "Bitcoin · BTC · bitcoin", no free text) and the form says CoinGecko prices it; the
  metal form says it is priced from the futures price (`GC=F`), which is close to but not
  the spot price, and that coins and small bars carry a premium. Open Edit holding
  from a normal holding row and record the initial focus. Opening from “Add cost”
  deliberately focuses Total cost basis.
- **Q-04** `[mac]` **Refresh prices.** On Net worth press "Refresh prices". **Expect:** the
  button reads "Refreshing…", a line says "Asking for 4 prices…" with "Stop", the window
  stays responsive. Look for overlapping content as the progress strip appears.
  The expected banner reads “3 of 4 prices refreshed, latest quote <time> · saved as
  today's snapshot”, with “Not priced: ZZQAX: not found”, “Undo” and “Dismiss”.
  The button rests for a minute. Record any different service response. If the
  refresh finishes too quickly to assess responsiveness, record that limitation.
- **Q-05** **What the refresh did.** **Expect:** on Brokerage's page VTI's Price is a
  plausible market price and its value is 10 times that; Brokerage's balance moved from
  `$21,000.00` by exactly the change in VTI's value (new value − `$3,000.00`); ZZQAX keeps
  `$10.00`. The Snapshots tab has a row for today, "Recorded by" "Price refresh"; the
  other accounts are carried forward (labelled so, not shown as changes of `$0.00`).
  Coins shows Bitcoin worth 0.5 × its price; Bullion shows Gold "priced from GC=F
  futures". Each page says when its prices are from. The banner shows the newest
  timestamp across the refresh. Individual prices can be older. Without recorded
  balances, Coins and Bullion do not add to net worth. Leave those accounts without
  recorded balances.
- **Q-06** **Undo.** Press "Undo" on the banner. **Expect:** VTI is `$3,000.00` again,
  Brokerage `$21,000.00`, today's snapshot is gone (2 snapshots), net worth `$126,901`.
- **Q-07** **Off means off.** Switch Prices off. **Expect:** the button is gone from Net
  worth and from every account's page. `grep -c -w -e VTI -e ZZQAX
  ~/MoneyQA/data/Logs/Money.log` is 0, while `money_log data 200 | grep -i price` shows
  the refresh with its counts. Remove the ZZQAX holding.

### R. Keyboard and menus

- **R-01** `[smoke]` **Screens.** Press ⌘1 to ⌘7, then ⌘, . **Expect:** Overview, Net
  worth, Expenses, Cash flow, Projections, Pay, Retirement, Settings, each selected in the
  sidebar. The first seven are in the View menu. Settings is in the Money menu.
- **R-02** **Add from anywhere.** From the Overview: ⌘N; Esc; ⌘I; Esc; ⇧⌘N; Esc; ⌘U; Esc.
  **Expect:** Expenses with "Add bill"; Cash flow with "Add income"; Net worth with "Add
  account"; Net worth with "Update balances"; Esc closes each without saving. The File
  menu's items do the same.
- **R-03** **Commands wait for a dialog.** Open "Add bill" and press ⌘2, then ⌘U.
  **Expect:** nothing happens behind the dialog; it stays open on Expenses. Esc.
- **R-04** **Dialog keys.** With each available Keyboard navigation setting, open
  “Add bill”. **Expect:** Category has focus first. Press Down, type `oth`, then Return.
  Check Other is chosen and the form stays open. Tab to Amount, type `1`, then Tab
  to Payee and enter `Keys test`. With navigation on, Tab reaches Pays debt before
  Date and later reaches the buttons. With it off, expect Tab to skip those controls.
  Check the month, day and year segments, Tags and Note, then Shift-Tab backwards.
  Press Return in a valid Date segment. Verify exactly one saved bill for `Keys test`,
  delete that bill, and repeat for the other setting. Record which steps were possible.
- **R-05** **Editing keys.** In "Add bill" type `hello` in Payee; ⌘A, ⌘C; click Note; ⌘V;
  ⌘Z. **Expect:** Note gets `hello`, then undo takes it away. The Edit menu's items work
  the same. Esc.
- **R-06** **A password field doesn't give its text away.** Before selecting QA Vault,
  verify a possible remembered unlock reads “Protected” with no figure. Open it, unlock
  if necessary and use “Lock now”. Check “Locked” and no figure. Put a harmless marker
  on the clipboard, type `abc` in the password field, ⌘A, ⌘C. In Terminal run `pbpaste`.
  **Expect:** not `abc` (the clipboard is whatever it held before). ⌘V into the field
  works. Unlock with the real password.
- **R-07** **Rows by keyboard.** Switch to QA Home and open Net worth › Accounts.
  With Keyboard navigation on, Tab to an account row and press Return. **Expect:** a
  focus ring and the same account page as a click. Repeat with navigation off and
  record where Tab stops. Buttons and account rows may be skipped in this mode.
- **R-08** `[mac]` **Window commands.** ⌘M, click the Dock icon, then use the green
  button. **Expect:** Money minimises, returns and enters full screen with the page
  centred at a capped width. Try a physical Escape key and record what happens.
  If needed use the green button to return to a window. Mark a physical-key check
  untested if the automation tool intercepted Escape.
- **R-09** `[smoke]` `[mac]` **Switching is instant.** In QA Home, press ⌘1 to ⌘7 one
  after another, then click each
  sidebar row; on Expenses click Spending, Budgets and Recurring bills in "Expenses view"
  (and, if QA Home has budgets from D-19, This month, This year and Grid on Budgets), and
  on Spending the Payees tab, then a payee's row (a click only selects it: double-click it,
  or press Return with it selected, to open its bills) and "All payees"; on Net worth click each tab
  and open and leave an account's page (on Holdings, if any account has holdings, "By
  kind" and "By holding"); on Projections click each view and "Year by year"; on Cash flow
  By month and Income; on Pay, if it has two people, each person. **Expect:** each new screen, page or view is there completely the moment you
  click or press: no fade or cross-fade, nothing sliding or growing into place, the
  segmented controls' highlight jumping straight to the new segment rather than sliding,
  the sidebar's selection moving at once. (Dialogs, menus and popovers may still fade in
  and out: that is not this check.)
- **R-10** `[smoke]` **Escape goes back, one thing a press.** In QA Home, on Expenses choose a
  tag in the Tags menu, a category beside the bill list, and type a payee in "Search bills".
  Press Esc five times. **Expect:** the cursor leaves the search (its text stays); the
  search clears; the category goes back to "All categories"; the tag filter goes; then
  nothing. The page never leaves Spending. Next, on Net worth open an account, then on
  Overview "Review accounts", and on Settings "Manage backups": one Esc on each does what
  its back button does. On Budgets open a category's bills: Esc returns to Budgets. Esc on
  Overview, Pay and Retirement does nothing. With a dialog, a menu or an "i" note open, Esc
  closes only that.
- **R-11** `[smoke]` **Go To….** Press ⌘K. **Expect:** a panel near the top of the window
  listing Overview, Net worth and its tabs, Expenses and its tabs and so on to Settings
  and Backups, with the cursor in its field. Type `pay`: Pay, then Payees (Expenses).
  Press Down, then Return: Expenses with Payees shown, at once. ⌘K again, scroll the list
  and click "Goals": Projections' Goals. Press ⌘K again and type `costco`: "Nothing
  matches “costco”". Esc closes it, and so do ⌘K again and a click outside. With "Add
  bill" open or QA Vault locked, ⌘K does nothing.

### T. How it looks

One check per screen, all in QA Home, each in four states: (a) Appearance Light at the
default window size, (b) Dark, (c) Dark with the window dragged as small as it goes, (d)
Light, Text size Largest, window as small as it goes. Scroll each page to its end in each
state. A check passes only if all four hold, on every part of the page: **no text or
figure is clipped, overlapping or running under the traffic lights; amounts are
right-aligned in their columns with their decimal points lined up; every label is readable
against its ground (nothing dark-on-dark or light-on-light); charts have their lines,
labels and legends; losses and negative amounts are told apart from gains.** When T-08
is done, set Appearance Auto and Text size Default. Check traffic-light alignment
after a relaunch at Largest as well as immediately after changing text size. Record
any difference. Record whether you inspected motion live or from a recording.

- **T-01** `[mac]` Overview.
- **T-02** `[mac]` Net worth: the Accounts table, Snapshots, Saved vs grew, Holdings, and
  Brokerage's page.
- **T-03** `[mac]` Expenses: Spending (Bills, Month by category, Payees), Budgets (This
  month, This year, Grid), Recurring bills. Hover a bill in Dark and verify both
  the date and category remain legible.
- **T-04** `[mac]` Cash flow: By month and Income.
- **T-05** `[mac]` Projections: Scenarios, Regular investment, Goals. The Milestones
  summary shows year one and up to year five. Check selected goals are distinguishable.
- **T-06** `[mac]` Pay.
- **T-07** `[mac]` Retirement. At both minimum widths, each income name should line
  up with its amount. The tax choice can move below. Inspect focus on the Year by year
  table. Four columns at narrow widths are expected.
- **T-08** `[mac]` Settings and the Backups page. Check all three File buttons fit the
  card, including “Export CSV”. After Largest, switch back to Default at 1075 pt wide
  and verify All books shows “QA Home” in full.
- **T-09** `[mac]` **Dialogs.** In Dark at the smallest window: "Add bill", "Update
  balances", "Add account", "Set budgets", "Add goal", "Export CSV", "New book". **Expect:**
  each fits the window (scrolling inside if it must), its buttons are reachable, its text
  readable. Check punctuation wraps with the filename in New book.
- **T-10** `[mac]` **Following the system.** Appearance Auto. In System Settings ›
  Appearance switch between Light and Dark while Money is open, then put it back as it
  was. **Expect:** Money changes with the system each time, at once, chrome included.
- **T-11** **Long and large.** In QA Kid add an account named
  `A very long account name that goes on and on and on, sixty!!` with balance
  `9999999999.99`. In Update balances save a second snapshot one day after the first,
  changing this account’s balance to `8999999999.99`. On Overview look in Biggest
  changes by account. **Expect:** the full name is kept in Edit account. On Overview
  and Net worth, the name fits or shortens with an ellipsis wherever necessary.
  Figures may be compact but never overlap. Archive the account afterwards.
- **T-12** `[mac]` **Smoothness.** Scroll the Bills list and the Net worth page quickly,
  hover across the charts, switch screens with ⌘1 to ⌘7 several times, and resize the
  window continuously for five seconds. **Expect:** no blank frames, stuck hover readouts,
  flicker or visible lag. Check live or in a continuous recording. If only stills
  are available, report what they show and leave continuous motion unverified.

### Z. Closing checks

- **Z-01** `[smoke]` **No panic, anywhere.** `grep -il panic ~/MoneyQA/*/Logs/*.log`.
  **Expect:** no file is listed.
- **Z-02** **The log holds no private data.** `grep -c -w -e Costco -e Fiberlink
  -e Employer -e Brokerage -e lotus-river-26 -e lotus-river-27 ~/MoneyQA/data/Logs/*.log`.
  **Expect:** 0 for every file (book names and file paths may appear; payees, sources,
  account names, amounts and passwords never).
- **Z-03** **The books are sound.** For each book, plain or encrypted:
  `for f in ~/MoneyQA/data/Books/*.json; do head -3 "$f" | grep -c -e '"version": 2' -e money_encrypted; done`.
  **Expect:** at least 1 for every file; no `.tmp` and no `.corrupt-` files in
  `~/MoneyQA/data/Books`.

### Save and recovery supplement

Run these additional cases on separate disposable fixtures after Z. Keep the original
check IDs and counts. Record the results separately along with the volume type and
the route used to quit. Exercise a plain book and a password-protected one.

- With Money closed, put a directory at `.money.lock` in a fresh QA data folder
  that contains test books, a legacy file and an abandoned temp. Expect a persistent
  read-only notice. Confirm no migration, cleanup, history maintenance or file changes
  on open or quit. With a normal folder, confirm a second instance is still refused.
- Make an edit and verify a daily copy exists. Save a copy of the outside test file
  and its checksum. While Money is open, replace the file with a different valid test
  book. Repeat with an in-place edit, a byte-identical replacement and a deletion.
  Edit locally and retry. Verify the outside file remains exactly as left and a
  deleted file stays absent. Try a password change too. The open book must retain
  its former password and edits if the rewrite failed.
- On a fresh fixture make Books unwritable after opening the book. Edit, then try
  the red window button, ⌘W, ⌘Q and Dock › Quit in separate runs. Confirm Cancel quit
  keeps the changes on screen. Restore permissions and use Retry, then reopen and check
  the edit. In a second run use Save a copy outside Books and Backups. Verify an
  existing file cannot be overwritten. Import the new copy to check the last edit
  and its password. Confirm the original file's checksum. The controlled test suite
  also pauses the saver to exercise timeouts without hanging a real disk.
- Repeat from the warning strip’s **Save a copy and quit** action. Cancel once,
  then save a new file and check that one verified copy is enough to quit. If
  Lock now was waiting on the failed save, relaunch and check that the original
  asks again. During a delayed password change, Retry must leave the error or
  readable-backup choice visible. If a save stalls while deleting a different book,
  verify the open book can still be recovered with its password.
- Repeat N-15 with a system lock during Set password. The question must return
  after unlocking, including after quitting while locked. Separately, make the
  disposable backup catalog unreadable before setting a password on a plain book
  with a deleted book’s name. Verify the rewrite stops, restore the original catalog
  and retry. Only the current book’s copies should be offered for removal. Repeat
  with the catalog inaccessible after setting the password, before pressing Remove.
  Restore access and choose Check again. Copies must remain until the newly counted
  removal is confirmed.
- On a case-insensitive APFS volume check a rename that changes only case. Also
  test an extra-folder backup and a separate recovery copy on an exFAT drive and
  in a Google Drive folder using disposable books. Reopen the copies and repeat
  with an existing destination to verify no overwrite. Money only writes files
  to the chosen location.
- In a copy of a current plain book change only the key `bills` to `bils`. Save the
  checksum. Opening must report the problem and retain all bytes, including if moved
  aside. Recheck an older file and a newer read-only file with P-08 through P-12.

### Update supplement

These need a Mac, the public project and **two real releases**, the second newer than the first.
**Run them in a Mac account of its own that has no real books**, never in the owner's: when an update
is undone, or its first start fails, macOS reopens Money without `MONEY_DATA_DIR`, on that account's
real data folder. Give that account an Applications folder it can write to. Record the results apart
from the numbered checks. Nothing here has been seen on a Mac yet.

- **First, the package.** `codesign --verify --strict --deep --verbose=2 /Applications/Money.app` on
  the older release and on the newer one's ZIP, unpacked with `ditto -x -k`. Both must pass: Money
  runs the same command on every download, and one that fails it is refused.
- **Launch.** Open the older release from /Applications. The button beside Settings turns, then is
  blue with a dot. `money_log` says `updates checked` once per launch. Leave Money open for an
  hour: no second line. Without a network (ask the person at the Mac), the button stays muted and
  nothing else is said.
- **The menu.** The app menu starts About Money, Check for Updates…, Settings…. Choose it on
  Overview, on the first-launch screen (a fresh data folder), on a locked book, with the sidebar
  hidden and with Add bill open. Each answers in a dialog, and Add bill keeps what was typed.
- **The card.** Hover the button, cross to the card, scroll it, open a release link (the browser
  shows that release). Repeat with Tab and Shift-Tab, and close it with Escape.
- **Download.** Press the button. The ring fills, Money stays usable, and a line says it was
  downloaded. Quit with ⌘Q and reopen: the version is still the older one, and Download is ready
  almost at once, since the verified copy was kept.
- **Restart and install.** Make an edit, then install within a second. Money closes, reopens by
  itself as the newer version and says so. The edit is there, About shows the new version, the
  window is where it was, there is one icon in the Dock, and no second "Money" is left in
  /Applications. Time it from the press to the window.
- **Permissions.** Note anything macOS asks: App Management ("Money was prevented from modifying
  apps"), Gatekeeper, the Keychain. Say which words, and what happened after Allow and after Deny.
- **A protected book.** Repeat with one unlocked and with one locked. The locked one is still
  locked afterwards. Note whether the Keychain asks for the login password, and whether Touch ID
  still works.
- **Wrong places.** Run Money from the DMG, and from ~/Downloads just after a browser saved it there
  (macOS then runs it from a hidden folder): "Move Money to Applications". A copy macOS runs from
  ~/Downloads itself updates in place. Drag Money to another folder while it is open, then Download:
  "Money was moved or replaced while it was open".
- **Another version in its place.** With an update downloaded, move the running Money.app aside in
  Terminal and put a copy of a different version there under the same name, then Restart and install.
  The same words, and the copy put there is untouched (`defaults read` its version).
  Then as a user who can't write to /Applications: "Money couldn’t install the update", before
  anything is downloaded.
- **A failed save.** Make Books unwritable, edit, and press Restart and install. The quit dialog
  opens, Cancel quit stays open on the old version, and Retry after restoring the permission
  installs.
- **An interrupted download.** Turn the network off halfway (the person at the Mac): "Download
  interrupted", and Retry download finishes.
- **A copy that doesn't start.** Only with a release made to fail for this: the old version comes
  back within about a minute and says the update didn't install.
- **Both processors,** if an Intel Mac is at hand.

## 6. Cleaning up

Not checks; do them even if the run was cut short.

1. In the main folder (`money_open`), for QA Vault: Settings › "Remove password" (the
   password is `tulip-anchor-58`), so Money removes its Keychain items. Quit every Money.
2. Put this Mac's preferences back:
   `[ -f ~/MoneyQA/prefs.backup.json ] && cp ~/MoneyQA/prefs.backup.json "$PREFS" || rm -f "$PREFS"`.
3. Leave `~/MoneyQA` where it is (the owner may want the books, logs and screenshots) and
   say in the report that it is there, and that the QA books Money moved to the Trash are
   still in the Trash.
4. Write `~/MoneyQA/report.json` and give the report (section 2).

## 7. What this doesn't cover

Say so in the report rather than guess at any of these:

- **Time.** Backups kept as Monthly after 30 days, a deleted book's copies going after 60
  days and the date rolling over at midnight. Use a controlled clock for those tests.
- **Other hardware and services.** An extra backup folder on an external disk or in Google
  Drive's or iCloud Drive's folder (and whether macOS asks for permission there); a Mac
  without the internet (prices' "no answer" state); 1Password filling a password field.
- **A new build over an old one.** The Keychain asking for the login password after an
  update (the app is ad-hoc signed), and a book made by an older build opening in this one.
- **A book with no currency** (the one question Refresh prices still asks), and the states
  that need a damaged or hand-made file beyond section P's.
- **VoiceOver.** Names and roles are checked by headless tests on the build server, not
  here.
- **The tax tables' figures** beyond the two worked examples in section I, and Retirement's
  arithmetic beyond the 4% rule's figure: both are unit-tested against their sources.

When the build changes, keep this file in step: a check whose wording or figure no longer
matches the app is a bug in this document, and a tester will report it as an observation.
