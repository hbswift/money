# Balance freshness (issue #41)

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
  independently. It is labelled **Kept unchanged**, retains its earlier meaningful date, and is
  counted among balances to review. Retyping the exact same amount in Update balances clears
  `is_pristine()` and saves `By::Typed`, which shows as **Typed · unchanged** on the new date
  (distinct from both `Kept unchanged`, a recorded `$0.00`, and `Not recorded`).
- **Compare / Balance dates sits in Net worth's fixed view row.** When on `Accounts` (and not
  on an account's detail page), `Compare | Balance dates` sits at the trailing edge of
  `networth/view-row`, switches instantly (`instant::Plain::accounts_view`), and shares the
  summary block and chart above (or beside on `Layout::wide()`). Balance dates keeps its own
  selected snapshot (`networth.freshness_snapshot`, defaulting to latest) so picking any
  historical snapshot — including the oldest — updates Balance dates and the summary block
  without rewriting Compare's pair. Earlier snapshots omit accounts first recorded only later
  and hide **Review N balances** (shown only on the latest snapshot for active accounts).
  Archived accounts recorded in a snapshot stay visible in the list but are excluded from
  attention counts and Review. Pressing Escape clears the attention filter back to `All`
  without leaving Balance dates.
- **Non-destructive review filter in Update balances.** Clicking **Review N balances** opens
  the existing Update balances dialog pre-filtered to the active accounts needing attention,
  while keeping every account in `UpdateBalances::lines` and in the live `New net worth`
  preview so saving never drops hidden accounts. Any line edited (or cleared) always stays
  visible even when switching back to the review filter, and changing the date away from the
  review date expands to all accounts so backdating never hides defaults. Provenance sits in
  a single-line **Balance as of** column (dialog widened from 660 to 780 pt) beside the
  dated baseline column so normal 11-account books still fit without scrolling and account
  labels remain level with their amount fields; live `Typed · unchanged` compares against
  the last recorded balance strictly before the chosen date, matching Balance dates after
  saving.
- **Carried/kept account page.** An account's own page uses `meaningful_date` for its balance
  heading (`Balance on Nov 19, 2026`, or `Balance in Nov 20, 2026 snapshot` when the earlier
  origin snapshot was deleted and `meaningful_date` is unknown), displays the full provenance
  note underneath, and omits the redundant `$0.00 (0.0%)` change line when the newest entry
  is a carried or kept copy of the previous balance.
- **Known trade-off (later-day review).** Because Money stores one snapshot per calendar day
  with no extra per-account confirmation field or age threshold, clicking **Review N balances**
  on a day after the latest snapshot records a new snapshot on today where the untouched
  accounts are honestly marked `Kept unchanged` (retaining yesterday's `Balance as of` date).
  The review bar states that other accounts are kept from their latest balances. Introducing
  an age-based staleness threshold is left to the owner.
