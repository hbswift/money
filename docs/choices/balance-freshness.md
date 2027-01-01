# Balance freshness (issues #41 and #46)

Choices made while building Balance dates and Update balances provenance without changing the
book format (`model::LEVEL` stays 2).

- **Derived purely from existing snapshot dates and `Balance::by` (`model::freshness`).** No
  new saved fields are recorded. Every account in a snapshot is classified as `Typed`,
  `Priced`, `Carried`, `Kept`, or `Missing`.
- **Origin walk stops on an amount mismatch.** For `Carried` and `Kept` balances, walking
  backward through earlier snapshots skips snapshots that omitted the account and stops at the
  newest `By::Typed` or `By::Priced` entry with the same cent amount. If an earlier snapshot
  holds a different amount (for example because the intermediate snapshot that established the
  current balance was deleted), the walk stops and `meaningful_date` is `None` ("Earlier date
  unknown") rather than attributing the balance to the wrong date.
- **Never overclaim confirmation for `By::Kept`.** Leaving a prefilled amount untouched in
  Update balances saves `By::Kept`; the records cannot tell whether the person checked it
  independently. It is labelled **Kept unchanged** and retains its earlier meaningful date.
  Retyping the exact same amount in Update balances clears `is_pristine()` and saves `By::Typed`,
  which shows as **Typed · unchanged** on the new date (distinct from both `Kept unchanged`, a
  recorded `$0.00`, and `Not recorded`).
- **30-day review rule (`REVIEW_AFTER_DAYS = 30`, issue #46).** One pure function
  (`AccountFreshness::review_reason(today)`, with `today` passed in from `App::today` so
  `model/` never reads a clock) drives Balance dates' headline, filter, **Review N balances**
  button, and the Update balances review set (when the latest snapshot is not dated in the
  future):
  - An active account needs review on the latest snapshot when its `Balance as of`
    (`meaningful_date`) is strictly more than 30 days before `today` (`d.days_until(today) >
    30`), whatever its origin (`Typed`, `Priced`, `Carried`, or `Kept`). Exactly 30 days old is
    fine, and dates on or after `today` (including future-dated snapshots) are never old.
  - Active accounts with no balance in the latest snapshot (`Missing`) or with an unknown
    earlier origin date (`meaningful_date == None`) always need review.
  - Archived accounts never need review.
  - The 30-day threshold is fixed, with no setting.
  - Provenance stays separate from review: a recent carried or kept balance still reads
    **Carried forward** or **Kept unchanged** with its earlier date, and the composition bar
    and legend keep showing how balances were obtained, while the review headline states clearly
    why review is (or is not) needed (for example `"2 balances older than 30 days"`, `"2
    balances to review"` with `"1 older than 30 days, 1 not recorded."`, or `"No balances need
    review"` with `"No balance is older than 30 days."`).
  - Later-day review resolves cleanly without a trade-off: reviewing old balances on a new day
    saves the untouched recent accounts as `Kept unchanged` retaining their recent `Balance as
    of` date, so they stay out of the review list.
- **Compare / Balance dates sits in Net worth's fixed view row.** When on `Accounts` (and not
  on an account's detail page), `Compare | Balance dates` sits at the trailing edge of
  `networth/view-row`, switches instantly (`instant::Plain::accounts_view`), and shares the
  summary block and chart above (or beside on `Layout::wide()`). Balance dates keeps its own
  selected snapshot (`networth.freshness_snapshot`, defaulting to latest) so picking any
  historical snapshot — including the oldest — updates Balance dates and the summary block
  without rewriting Compare's pair. Earlier snapshots omit accounts first recorded only later
  and hide both **Review N balances** and the review filter, describing the historical
  snapshot's origins and dates without claiming anything needs review today. Archived accounts
  recorded in a snapshot stay visible in the list (sorted last) and are excluded from review.
  Pressing Escape clears the review filter back to `All` without leaving Balance dates, and
  rolling the calendar date (`App::roll_date`) updates review counts live, drops a filter
  that becomes empty or a no-op (when every listed account needs review), and safely expands
  an open Review dialog to all accounts while preserving typed edits and the chosen date.
  Balance dates hides the review filter whenever every listed account already needs review.
- **Non-destructive review filter in Update balances.** Clicking **Review N balances** opens
  the existing Update balances dialog pre-filtered to the active accounts needing review
  (or showing all accounts directly when every listed account needs review, or when the latest
  snapshot is dated after today), while keeping every account in `UpdateBalances::lines` and
  in the live `New net worth` preview so saving never drops hidden accounts. When opened from
  Review on today's date (whether filtered or showing all accounts because every account needs
  review) and any reviewed account is prefilled, the review bar notes that retyping an amount
  confirms it's still right (leaving it untouched keeps its earlier date, whereas retyping the
  same digits records `By::Typed` and clears it from the review list). Any line edited (or
  cleared) always stays
  visible even when switching back to the review filter, and changing the date away from the
  review date expands to all accounts so backdating never hides defaults. Provenance sits in
  a single-line **Balance as of** column (dialog widened from 660 to 780 pt) beside the
  dated baseline column so normal 11-account books still fit without scrolling and account
  labels remain level with their amount fields; live `Typed · unchanged` compares against
  the last recorded balance strictly before the chosen date, matching Balance dates after
  saving. When saving from Review clears every balance needing review so the Review button
  disappears, focus moves onto Balance dates' account list.
- **Carried/kept account page.** An account's own page uses `meaningful_date` for its balance
  heading (`Balance on Nov 19, 2026`, or `Balance in Nov 20, 2026 snapshot` when the earlier
  origin snapshot was deleted and `meaningful_date` is unknown), displays the full provenance
  note underneath, and omits the redundant `$0.00 (0.0%)` change line when the newest entry
  is a carried or kept copy of the previous balance.
