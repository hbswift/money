# What each release changed

Written by hand, for the people who use Money. The app shows it before an update is downloaded,
and `scripts/release` won't make a release its version isn't described in here.

One heading per version, newest first, and one line per bullet:

    ## 0.2.0
    - Compare two balance dates side by side.

## 0.4.0
- See why your net worth changed. Click the change under your balance on Net worth to see how much came from deposits and withdrawals, debt payments, and growth and costs.
- What changed? on Expenses shows which categories and payees pushed your spending up or down, compared with an earlier period.
- Trends on Expenses follows one category or payee month by month. It shows the number of bills and the average bill, so you can tell higher prices from more visits.
- Calendar on Cash flow puts your scheduled income and the bills you have reminders for together, one month at a time.
- Hide amounts while you share your screen. Click the eye button or press ⇧⌘H to hide every amount and chart, and again to show them. Names, dates and notes still show.
- Balance dates, under Accounts on Net worth, shows when each balance was last updated. Balances more than 30 days old are listed for review.
- If you rename or delete a tag while looking at a budget's bills, Spending no longer goes back to the old tag.

## 0.3.2
- Money is quicker when you have years of records. Moving between screens takes about a third less time.
- Changes to a book save in about half the time, and going through a large CSV import responds much faster.
- Trackpad scrolling keeps pace with your display, including 120 Hz screens.
- When you open a list of choices, the current one is highlighted.
- Undo and Redo in the Edit menu are grayed out when there is nothing to undo or redo.

## 0.3.1
- Overview puts net worth first and groups spending, utilities and the ten-year projection in one row. Select any figure to see the details.
- Headings, buttons and amounts line up across screens. Keyboard focus and selected rows are easier to see in light and dark mode.
- When you import transactions, each filter shows its count. An underline marks the active filter.
- Cash flow shows the dates covered by the totals, even when the months span several pages.
- Bills and income use the same amount field. Typing a currency symbol keeps the digits in place.

## 0.3.0
- Import bank and card transactions from CSV files. Choose Import CSV on Expenses, or drop the files in, and go through them before anything is added.
- Chase cards, Chase checking and American Express files are recognized. For any other bank, you match the columns once and your book remembers them.
- Money skips card payments and transfers between your accounts, and rows you've imported before, so nothing is counted twice.
- If a row looks like a bill or receipt you already entered, Money asks you instead of guessing.
- Categorize, tag or skip several rows at once, and have Money remember a merchant's category for next time.
- Stop partway and come back: an import is kept as a draft in your book until you post it.
- Files are read on your Mac and sent nowhere.
- Once this version saves a book, older versions of Money can open it but not change it. If you use Money on more than one Mac, update them all.

## 0.2.2
- Show bill now scrolls to the bill it selects, however far down the list it is.
- "Bill added outside this period" goes away once you're looking at a period that includes the bill.
- Edit budgets now says correctly where Tab takes you.
- Choose dates on Cash flow shows the same clear warning as Expenses when the end date is before the start date.

## 0.2.1
- Totals, lists and headings line up across every screen, with the same spacing, dividers, notices and Back links throughout.
- All bills on Overview always shows every bill, even if you were last looking at one payee.
- Open a budget to go straight to its bills. Going back returns you to the same place.
- If a budget or balance can't be saved, Money takes you to the amount that needs fixing.
- ⌘N adds a bill without leaving Budgets or Recurring bills.
- Long category names no longer cover budget amounts, and Last 12 months shows the year beside each month.
- Snapshots fits all its columns in a small window, and the selected row is easier to read.
- Warnings in forms stay in view in small windows.

## 0.2.0
- See where your spending went: on Expenses, choose Flow beside By category for one total that splits into your categories.
- Click a category in Flow to see its bills, or Utilities to split it into electricity, gas, water and the rest.
- Flow follows your tags, so choosing a trip's tag shows what the trip cost and what it went on.
- Categories where refunds outweigh spending are listed under the chart, and the total still adds up.
- Pick a single month from the period menu on Expenses, without typing its dates.

## 0.1.0
- The first public release of Money, a private home for your finances on the Mac.
- Net worth: update your balances when you like, and see what changed, what you saved and what grew.
- Expenses: log bills, set budgets, and get reminders of the bills that come round.
- Cash flow: record income by hand or on a schedule, and see what you keep each month.
- Projections: compare scenarios up to 40 years out, and set goals.
- Pay: go from salary to take-home, with US federal and state income tax worked out if you want it.
- Retirement: see whether your savings last, and how early you could retire.
- Your data stays in files on your Mac, with automatic backups and an optional password and Touch ID.
- Money checks for updates when it opens, and downloads or installs one only when you say so.
