# Net worth

**Net worth.** (Per book.) Accounts are assets (cash, investments, retirement, property, vehicle, other) or
liabilities (mortgage, loan, credit card, other). "Update balances" opens a form listing every
active account, prefilled with its latest balance, with a date (default today) and optional note.
Errors sit below their fields so each account stays level with the amount being edited.
Saving with an invalid date or amount focuses the first one and brings its row and error into view.
Opened from Overview's monthly review for a day gone by, no amount is filled in.
Saving records a **snapshot**. One snapshot per date: saving again on the same date replaces it.
A balance may be below zero wherever one is typed (Add account's opening balance as well as
Update balances): an overdrawn account, or a debt in credit (a card paid over). A liability
below zero is the lender owing you: it is written as a credit ("$120.00 credit") in the
ordinary ink, never with a minus or in the loss colour, and it raises net worth.
The screen shows current assets, liabilities and net worth; the change since the previous snapshot
(amount and percent, clickable to open **Saved vs grew › Breakdown** for that snapshot pair) in total and per account; a net-worth-over-time line chart above what its
five tabs show, or beside it in a large window (**Overview**, **Accounts**, **Snapshots**,
**Saved vs grew**, **Holdings**); and the
snapshot history with edit and delete (ten rows before it scrolls, or as many as fit a taller
window). Note and Recorded by narrow first. If the amounts still need more room, the table
scrolls sideways with Date pinned. **Overview** is the default first tab: for the latest
snapshot it shows **Liquid**, **Investable** and **Total** net worth (with a one-line summary of
the active debt rule and clickable drill-down pages showing the exact equation and every
contributing account) plus **Assets by class** as two rings (**All assets** and **Liquid
assets**) paired with one shared table whose rows drill into each class's contributors and
reconcile any split accounts. Every account starts from its category's default tier and asset
class and can be overridden in **Net worth choices** (from **Review accounts** or inline inside
Add/Edit account), including a fixed percentage split (`1..=9999` bps) of a mixed asset account
into a second distinct class (with `Commodities` available as an asset class). When comparing
earlier snapshots, Overview clearly labels the latest snapshot's figures and repeats Total net
worth on the latest snapshot alongside Liquid and Investable. **Accounts** is the compare view
for any two snapshots (default: latest against the one before), listing each account's balance
in both, the difference, and totals. A **Compare / Balance dates** switch at the trailing edge
of the view row switches Accounts to **Balance dates** for the chosen snapshot (default:
latest): a summary bar and legend of how each account's balance was obtained (**Typed**,
**Prices refreshed**, **Carried forward**, **Kept unchanged**, or **Not recorded**), a review
headline and filter for active accounts needing review on the latest snapshot (any active
account whose **Balance as of** date is more than 30 days before today — strictly over 30 days,
however it was obtained — or that is not recorded or has an unknown earlier date; archived
accounts and dates on or after today never need review, the filter is hidden when nothing needs
review or when every listed account already needs review, and it clears on Escape), a
**Review N balances** button (on the latest snapshot, hidden when nothing needs review or in
read-only newer books) that opens Update balances focused on those accounts while keeping every
account in the saved snapshot (any edited row stays visible, changing the date expands to all
accounts, and an open Review dialog expands safely to all accounts if the calendar day rolls
over), and a table showing each account's status in the snapshot, its **Balance as of**
date (the last snapshot that typed or repriced that amount, so a balance carried forward by a
price refresh or left untouched in Update balances keeps its earlier date and origin even when
it is recent enough not to need review), its **Last typed** date, and its balance (keeping a
recorded `$0.00` apart from `—` Not recorded, and marking a retyped identical amount
`Typed · unchanged` without ever claiming confirmation for a kept value). Earlier snapshots
keep showing origins and dates without claiming anything needs review today. The 30-day review
threshold is fixed (no setting).
**Update balances** shows each account's **Balance as of** date and origin inline beside the
dated previous balance column, updates to `Typed` / `Typed · unchanged` / `Not recorded` live
as fields are edited, and offers the **All / Review** toggle when opened from Balance dates
(omitting the toggle when every listed account needs review, while still noting whenever any
reviewed account is prefilled that retyping an amount confirms it's still right).
An account's own page uses its last meaningful balance date in the balance heading (or
"Balance in <date> snapshot" when an earlier origin snapshot was removed) and states how the
latest balance was obtained (omitting a redundant `$0.00` change line when carried forward or
kept unchanged).

**Milestones** (issue #43). Snapshots has a second view, by a **Snapshots / Milestones** switch at the
trailing edge of the view row: the dates the person has marked on their history, each with a name and an
optional note. **Add milestone** is beside the chart on every view that has it, and in the list. The date
starts at today and can't be later ("For a target still ahead, add a goal in Projections."). Money never adds
one itself, and they never change a snapshot, a balance or an account.
The chart marks each with a dashed line and its number, and a dot on the net worth line on a day with a
snapshot; between snapshots there is no dot, as nothing was recorded there. Close numbers share a label.
Pressing a number goes to the list with its milestones chosen; Escape or leaving Net worth lets them go.
The list goes by date with the chart's numbers. A row has the date, the name, the note and the net worth
recorded that day, or "Nothing recorded that day" and, if one is within 30 days, the nearest snapshot's
figure with its date. One
before the first snapshot or after the latest has no marker, and its row says so. Pressing a row
opens it to edit or remove (after asking). **Show on chart** hides the markers until it is switched back, another
book is opened or Money quits.
Before the first snapshot, a book's milestones are listed under the prompt to record balances. CSV files
don't have them. The choices are in [milestones](../choices/milestones.md).

**Credit limits.** A credit card may have a **Credit limit**, typed in Add account (beside
Current balance) or Edit account; no other category has the field. Blank is none, anything else
must be above zero, and changing the category to something else drops it on Save.
A card's own page then shows, under its balance and change, its **Utilization** (a percentage
and a bar) and its credit limit. Overview shows **Credit cards** between the debt rule and
Assets by class (in a large window, under the debt rule in the left column): Used, Total credit
limit, Total utilization with a bar, and the latest snapshot's date.
Utilization reads the latest snapshot only, even when the account's newest balance is older; a
recorded zero is a balance (0.0%). The total limit adds every limit on an active card. Used, and
the total utilization, cover the active cards with both a limit and a balance: a card in credit
has used $0 and its limit still counts. When that isn't every card with a limit, the percentage
says what it covers ("22.5% of $16,000.00 used", beside a $20,000.00 total); when it is none, Used
is a dash and the utilization "Unavailable". A card with no limit, or archived, is left out and
shows neither figure on its page. Over the limit the real percentage is shown (108%, or ">100%"
where it would round to 100%) with a full bar, both in the loss red, from the first cent over and
not at exactly 100%. With no limit on an active card, nothing of this is on screen. With no
snapshot, or none of the accounts recorded in the latest one, Overview shows its existing prompt
instead of the band.

**Places.** An account may say where it is held ("Held at": Fidelity, a bank, a wallet): a
name on the account, nothing more, offered again under the field once used. When any active
account names one, Net worth's table lists Assets and Liabilities each under place headings
with a subtotal in both snapshots and the change (a heading folds its accounts; a bank with
savings and a mortgage shows in both halves and is never netted; accounts with no place sit
under "No place", last). Update balances, Projections' assumptions and Overview's "Biggest
changes" (a By account / By place switch) follow the same groups. A book that names no
places looks as it did.

**An account's page and its holdings.** A row of Net worth's table opens the account's own
page (keeping Net worth's fixed tab row; back with "‹ Accounts", or "‹ Holdings" when opened
from Holdings, or via the tabs or sidebar): its balance and change, its balance over time,
"Edit account", and for an asset what it holds. A holding is a ticker and a number of shares
(fractions allowed, with an optional value today from a statement), or without a ticker a
name and an amount. Whatever the holdings don't account for is Unallocated, worked out, never
typed and never negative; the total row is the balance. Holdings that come to more than the
balance are allowed and shown in amber (a note, a piece of the bar, their own row), and one
button records their total as today's balance. The holding form shows the allocation directly
under the value being entered, before the optional cost. Holdings are the account's current make-up
(`Data::holdings`), not part of snapshots.

**Crypto and metals.** "Crypto" is an account kind whose place ("Held at") is the exchange or
the hardware wallet, so it groups like everything else. A holding can be a coin, picked from
a list bundled with the app that shows and stores its CoinGecko id, with how many; or
physical metal (gold, silver, platinum, palladium) with a weight in troy ounces or grams,
priced from the front-month futures symbol (`GC=F`, `SI=F`, `PL=F`, `PA=F`). The screen says
that this is the futures price, close to but not the spot price, and that coins and small
bars carry a premium the app doesn't know; the value can be typed instead. Metal held as a
fund is an ordinary ticker. Both are refreshed by the same button, under the same Prices
switch, with the same "as of" time and failure states.

**Refresh prices.** Settings › This book has a **Prices switch, off until the owner turns it
on**; turning it on is the agreement to both services (Yahoo Finance for tickers and metals,
CoinGecko for coins), and there is no dialog afterwards. What is sent and to whom is behind
the "i" beside the switch. **While the switch is on**, a button on Net worth and on an
account's page (when the book holds anything a price can be fetched for) asks Yahoo
Finance's chart endpoint for each ticker's price and CoinGecko's simple price for every
coin at once, off the UI thread, and can be stopped; with the switch off there is no
button and nothing can be sent. Turning it off stops a refresh under way: no other
request is made, and what the one already out answers is dropped, so nothing is repriced
or recorded in a book whose switch is off.
The book's currency is the one chosen in Settings and isn't asked
for; only a book whose file names none (or one outside the list) is asked, from the same list
of thirty, never free text (the list starts on what its symbol settles, if anything). Holdings of debts and of archived
accounts are neither asked for nor repriced (and the button isn't on their pages). Answers
that land while Update balances or a holding's form is open wait until it closes, and are
applied in the currency the refresh was started with, never one guessed afterwards. A holding priced in the book's currency becomes shares times price; one
in another currency is left as typed and says so. A refresh that priced something is the
day's snapshot (a later one the same day replaces it): a balance typed by hand that day
stands, other accounts with repriced holdings move by what their holdings moved, and the rest
are carried forward and labelled so rather than shown as a $0.00 change. Snapshots has a
"Recorded by" column (Typed / Price refresh / Typed, then prices refreshed). A banner says
what happened (how many prices, when they were quoted, what wasn't priced and why: not found,
no answer, refused for now, unreadable) with Undo, offered whenever something was repriced
and only while the holdings and that day's snapshot are still exactly what the refresh left
and nothing has been recorded for a later day since;
a refresh that priced nothing makes no snapshot, and neither does one that moved no recorded
balance (it repriced only accounts with no balance yet: the banner says so), unless the day
already has one. The button rests for a minute. The default comparison is still the snapshot before.

The result banner pairs the outcome with a mark. A tick means the refresh succeeded,
a warning flags partial results, a cross marks failure and an information symbol marks
a stopped refresh. The text identifies the affected holdings.

**Saved vs grew** (B4). A tab of Net worth with a **Breakdown / By account** switch at the
trailing edge of the view row (default: **Breakdown**). **Breakdown** explains the net worth
change between the two picked snapshots (also opened by clicking the change line beneath the
headline balance on any Net worth tab): a waterfall chart from the earlier balance through
**Net deposits & withdrawals**, **Debt payments**, **Growth & costs**, and any **Missing
inputs** to the later balance, paired with an expandable **What changed** table whose parts
sum to the exact cent change. Opening a part shows its contributing accounts (each linking to
its account page), recorded `$0.00` entries kept distinct from unknown ones, and under **Debt
payments** each debt's balance change and linked debt payment bills (counted once, clickable
to open Edit bill in writable books). Changes with missing Money in and out entries or
missing balances on a snapshot date are separated under **Missing inputs** with **Edit
amounts** / **Enter amounts** opening the existing Money in and out editor (omitted in
read-only newer books). Both snapshot dates remain visible (since the span can differ from
Cash flow's calendar month), and pressing Escape collapses open parts without leaving
Breakdown. **By account** shows each account's net paid in, its growth and costs (the change
less what was paid in) and the change to net worth, with totals. What was paid in between two
adjacent snapshots is typed once per account in "Money in and out" (blank is unknown, never
zero), or, for a debt, read from the bills linked to it with "Pays debt" in [earlier, later),
plus an optional adjustment (a debt's payments dialog: Link a bill, each bill opens its
form). A bill logged from a reminder counts with no entry at all. A span of several snapshots
adds its pairs; an account with any unknown pair shows its change only. Recording a snapshot
inside a span that has amounts asks first ("Change these snapshots?") and removes them.

**Holdings across accounts** (B8). A tab of Net worth: every holding in the book grouped by
holding (a ticker, a coin, a metal, a named holding) or by kind, with a ring, accounts,
shares, weight and value; a group opens its own page (each account's share). Weights use
holdings only. A note says which accounts' holdings differ from their balance, with Review
balances; Add holding asks where it goes first. A holding may carry an optional total cost
basis: the account page's Holdings select shows Cost and gain (value less cost for what is
still owned; a dash for no cost).
