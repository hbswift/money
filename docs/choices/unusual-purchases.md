# Review unusual purchases (issue #38)

A page over Spending that lists the period's bills that are much larger than the ones before them,
and the ones that may be entered twice. The rules are in `model/unusual.rs`, what is saved in
`model/unusual_settled.rs`. The [spec](../spec/expenses.md) says what the page does, and
[decisions](../decisions.md) what the owner settled.

## When it runs

- **Only on the page.** `App::unusual_review` is called by the page and its buttons, once per change
  to the book or the period. Nothing is counted or shown anywhere before. The line after an import
  has the same button, for an import that added bills, without having looked.
- **The button is in the view row**, before All spending / Utilities only, so it is in view wherever
  Spending is scrolled to. The bill list's toolbar has no room for it on one line at 1180 × 760. In
  a window too narrow for it there (under about 1,055 points with the sidebar shown) it is "Unusual
  purchases" over the bill list, beside the count. Go to has the page too.
- **An import never changes the period**, and neither does its button. Opened from there, the page
  says how many of the imported bills are dated outside the period, with one button that changes it to
  the dates of them all. Opened in any other way it says nothing of an import.
- **It checks every bill in the period.** All spending or Utilities only, tags, the category, the
  payee and the search don't narrow it, and wait as they were. With one on, the page says so. A
  filtered Spending would otherwise say "nothing unusual" of bills it never looked at.
- **While a budget's or a Cash flow month's bills are shown** it checks those dates, from Go to too.

## What is listed

- **Earlier bills only.** A bill is compared with bills dated before its day, and a recurring charge
  is worked out from them alone, so an old period lists the same whatever comes later.
  Adding or changing an earlier bill does change it.
- **The payee first:** its last 8 bills in two years, if there are 4. Else its category's last 8 in a
  year, if there are 8. The card says which. A new payee is never listed for being new, but a large
  first bill is compared with its category.
- **Three tests, all of them to pass:** half as much again as the median (three times for a
  category, which is a looser guide); further off than 2.5 times what those bills usually are; and
  half a typical bill of the book more. The spread is measured in ratios, so a shop whose amounts
  run from $20 to $300 is given room and a steady one isn't flagged for a dollar. The last test
  takes the median of the year before rather than an amount in dollars, so it means the same in yen.
- **What came before excuses it:** about as much (two thirds or more) around the same time a year or
  two earlier, or twice in two years. That covers winter heating, a yearly fee beside a monthly
  plan, and a second large order. One large bill excuses nothing: a second $390 is listed too.
- **A first winter** has no winter to compare with, so a heating bill can be listed once or twice.
- **Large one-off categories** (travel) vary so much that only something far larger is listed, and
  nothing is when the category had about as much within the year.
- **Recurring charges:** the subscriptions' own code says whether the bill continues one
  (`Data::charged_before`), and a yearly or twice-yearly plan needs only the charges that page
  needs. Then it is compared with the price before, says "Recurring charge went up" and leads to
  Subscriptions, while the charge is on that page. Smaller rises are left to that page. Only the
  first bill at a new price is listed or not. Whether it stays is for later bills to say, so the
  words don't claim it.
- **Refunds and zero bills** are neither listed nor compared with. A bill whose whole amount came
  back from the payee within 90 days isn't listed, and nothing is compared with it: $390 charged and
  given back doesn't excuse the next. That is the one way a later bill changes an old period. A
  month given back leaves a gap in its plan, so the next rise may read "Larger than usual" instead.
  A yearly plan's isn't listed after such a gap unless the plan is saved: too few charges are left
  to know it by.
- **A purchase on the day a plan is charged** is a purchase, whichever was entered first.
- **Bills that pay a debt** aren't checked for size (paying extra is on purpose) but the same payment
  twice is listed.
- **Bills dated after today** are checked like any other when the period holds them, as they count in
  Spending's figures for it.
- **Split bills** are compared whole with the payee's. With too few of those they can't be compared:
  a split bill has no one category. Its parts do count among their categories' bills.
- **Twelve at a time,** the ones with the most beyond the usual, newest first. The page says how many
  more there are, and they come up as these are settled. The count beside To review is of all.

## Possible duplicates

Same payee, same amount, to the cent:

- **On one day:** listed, unless two days of the past year had it twice as well. So two phones at one
  price are listed in the first two months and no more. An amount under half a typical bill, or on
  the book's first day when nothing says what is typical, is listed only for a charge that came on two
  days before and always at least 20 days apart: StreamFlix twice, but not two coffees.
- **Up to 5 days apart** (as far as CSV import looks, for a bill typed on the day and posted later):
  only when that amount hasn't come sooner than 20 days there in the past year. Round prices paid
  often aren't listed. The pair belongs to the later bill's period.
- **Bills with no payee** also need the same category and note.
- **A bill is listed once.** One in a possible duplicate isn't listed for its size too.
- **Another name for the same payee** isn't matched here. CSV import compares those as it reads them.

## What is kept

`Data::unusual`, left out of the file while empty. `LEVEL` stays 3: no release has had it yet.

- **Looks right** is the ids of the bills it was pressed on. A pair is settled as a pair: a third one
  that day is listed again, and a bill settled for its size says nothing of a twin added later. Nor
  does a settled pair say anything of either one's size, which nobody was asked about: with one of
  them deleted or changed, the other can be listed for its size. Two left of three are still settled.
- **After an edit it holds** for another payee, category or note, and is forgotten for another amount
  or date: that is a bill nobody has looked at. A deleted bill's is forgotten, and a pair's with
  either of them.
- **A hidden payee is a name.** Renaming one of its bills only moves that bill. When its last bill
  gets a name no other payee had, the payee was renamed and stays hidden. Merged into a payee that
  was there already, its bills are checked: hiding a large payee behind the person's back would be
  worse than asking once more. The ids of bills renamed so far are kept to tell the two apart.
- **Taking back:** Review again on a card under Reviewed, and Show again in Hidden payees under it.
  Reviewed follows the period. Hidden payees are all listed whatever the period.
- A bill settled and no longer unusual (an earlier bill changed) isn't under Reviewed either. If it
  stands out again it is there, still settled.

## How well it does

`model/unusual_simulation_tests.rs` makes 60 households with three years of made-up bills (about 306
a year: groceries, fuel, a department store, restaurants seen once, coffee, heating, plans that
rise, yearly insurance, clinics, trips) and plants bills in the third year:

| Ordinary bills listed | A year |
| --- | --- |
| First year | 1.1 |
| Second and third | 0.4 |

| Planted bill | Found |
| --- | --- |
| Electricity at 2, 2.5 and 3.7 times the usual | 87%, 100%, 100% |
| Groceries (which vary a lot) at 3, 4 and 6 times | 38%, 70%, 93% |
| A $1,450 first visit to a dentist | 100% |
| The same groceries twice, on one day or 2 days apart | 100% |
| The same plan twice on one day | 93% |

Comparing with 6 or 12 bills instead of 8 changed these by a few points either way. Eight fit the
chart with their amounts. Checking all of 10,000 bills takes 10 to 40 ms in an optimised build, and
under 200 when they are all one payee's within a year with a hundred large ones among them.

## On the page

- **The median line never crosses an amount.** One that would be on it is written above it.
- Amounts over the bars are whole units (with cents when every bar is under 100), then short, and
  when those don't fit only the bill's own. Each bar says its date and exact amount under the pointer
  and to VoiceOver, and in a category's chart its payee.
- **The list scrolls** once it is taller than the window leaves for it, so the card stays beside it.
- **While amounts are hidden** a reason says only what the bill was compared with, not that it was
  larger or that a price went up, and the chart is covered. That a bill is listed at all still shows,
  as does "Two charges on the same day".
- **Looks right and Hide** go on to the next one and offer Undo. Focus stays on the button, and the
  page scrolls to keep it in view where the card is under the list.
- **Nothing here deletes a bill.** A pair's card says where that is done.
- **Nothing to compare** is said of a period with only refunds, bills given back, debt payments and
  hidden payees' bills.
  Too little history is for bills that had too few before them.
- **Pressing the Spending tab** closes the page, as ‹ Spending and Escape do. Those go back to the
  button it was opened with.
