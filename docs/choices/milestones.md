# Milestones on net worth history (issue #43)

Named dates the person marks on Net worth's chart. The rules are in `model/milestones.rs`, the list,
form and confirmation in `networth/milestones.rs`, and the markers in `ui/plot/events.rs`, which Life
events draws with too. The [spec](../spec/net-worth.md) says what the page does.

## What is saved

- **A list of their own**, `Data::milestones`: a name, a date and an optional note. Nothing else in
  the book reads it, and nothing done to one touches a snapshot, a balance or an account, or the
  other way round. `model::LEVEL` stays 3: no release has had it since it was raised.
- **Only by hand.** Money never adds or suggests one.
- **Today or earlier.** A date still to come is refused, with a pointer to Goals in Projections.
  Projections' Scenarios already had a heading "Milestones", for net worth in years to come. It now says
  "Projected milestones".
- **One line of text each**: spaces and line breaks are tidied to single spaces. A name has at most 60
  characters and a note 200. Two can have the same name or day, and each has its own number.
- **Copies of a book** (a duplicate, an import, a backup) carry them, as they are in its file. **CSV
  export leaves them out**: it has bills and snapshots, and a milestone is in neither. Changing the
  currency changes nothing in them.
- **A hand-edited file.** A date still to come is kept, listed without a marker, and says so; so is
  one saved today if the Mac's clock is put back. Two with one id become two with an id each, so that
  removing one leaves the other. A day that doesn't exist is damage, as it is anywhere in a book
  ([data](../data.md)).

## Where it is

- **The list is Snapshots' second view**, by a switch at the end of the view row, as Accounts has
  Compare and Balance dates. It is the history tab, the chart is right above the list (or beside it in
  a large window), the five tabs stay, and Overview's figures get nothing more under them. There is
  one list, with no short copy of it elsewhere. Go to has it too.
- **Add milestone is beside the chart's line switch** on every view with the chart, small and neutral,
  and in the list's heading when the list shows. The toolbar keeps Add account and Update balances. Where
  the chart is narrow the dates beside it give way, measured, so they are never cut.
- **Saving goes to the list**, with the milestone chosen. A date the chart can't show would otherwise
  seem to have gone nowhere.
- **Show on chart is for the session**, and on again at the next launch or in another book, as the chart's own Net worth
  or Assets & liabilities switch is. Remembered, it could hide a milestone long after anyone knew why. It is in the
  list's heading, under the chart, as there is no room for it beside the chart in a small window.

## On the chart

- **A dashed line with its number above the plot.** On a day with a snapshot there is a dot on the net
  worth line too, as there is a balance. **Between two snapshots there is no dot**: the line there
  only joins them.
- **Across, it is placed by days between its two snapshots.** The chart spaces snapshots evenly, so a
  month and a year can be as wide.
- **Net worth's chart has no range control**: it always shows every snapshot. So the only milestones
  without a marker are the ones before the first snapshot, after the latest or still to come, and the
  row says which. The list's numbers go by date through all of them, and nothing shown or hidden
  changes a number. With fewer than two snapshots there is no chart and the rows say nothing of one.
- **Numbers too close to stand apart share a label** ("3, 4", "1–7"), as in Life events. Pressing one
  chooses all of its rows.
- **Pressing a number goes to the list** with its milestones chosen and the focus on the first. The
  row has everything there is to see, so there is no card over the chart. Resting on a number names
  them. Escape lets the choice go, and so does leaving the screen.
- **The numbers sit above the plot, outside the points' own hover**, so the readout under the chart
  and the two snapshots compared work as before. On a compared snapshot the milestone's dot goes inside its
  ring. With Assets & liabilities on, the dot stays on the net worth line.
- **The numbers are not Tab stops.** The list has the same ones in the same order.
- **The room for the numbers stays** while a book has a milestone, so hiding them moves nothing. A book
  without any has its chart as it was.
- **Four colours that are never blue**, by number, shared with Life events. A book with another
  colour can have its line in one of them, which is why the number is always there.

## What a row says of net worth

- **The recorded figure on a day with a snapshot.** On any other, "Nothing recorded that day", and the
  nearest snapshot's figure with its own date if it is **at most 30 days away** (`NEAR_DAYS`): the
  earlier of two as near. Nothing is worked out between them.
- **Further than 30 days it gives no figure.** What was recorded in 2025 says nothing of a home bought in
  2019. Thirty days is also how old a balance may be before Balance dates asks to review it, and someone
  who records monthly always has a snapshot within about 15 days of any day in between.
- **Pressing a row opens it**, with Remove inside, as in Life events. The question to remove has the name
  under its title, not in it: a title can't break a name that is one long word.
- **After removing one** the focus is on the row that takes its place, or on Add milestone when it was the
  last.
- **While amounts are hidden** the figures are covered, and the names, notes and dates stay, as
  everywhere. The chart is covered with its markers.
