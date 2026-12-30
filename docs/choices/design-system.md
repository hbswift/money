# Money UI audit and redesign

The first question on Overview is “What am I worth, and what changed?” Give the total
and history the first line of sight. Use the next row for comparisons, then show the
individual accounts and bills that explain the numbers. Keep the most useful action
in the same place as the person moves between views.

The [shared widget specification](../ui.md#spacing-and-borders) gives the exact spacing,
type, icon, colour, radius and shadow values. These are the changes behind it.

## Before and after

| Area | Before | After and why |
| --- | --- | --- |
| Page and sidebar | A 31-point page edge, 13-point title gaps, a gradient sidebar and a selected row that changed colour with the book. | Align the toolbar, tabs, notices and page to 32-point gutters. Keep navigation blue across books. The book tile and chart still identify the open book. |
| Overview | Three outlined, shadowed cards and coloured row icons competed with the net worth chart. | One quiet surface holds three equal targets separated by two inset rules. A chevron and independent focus outline identify each link. Smaller graphics leave room for the comparison dates. Neutral row icons let signed changes stand out. |
| Empty screens | The new book offered the same actions in its toolbar and again below three numbered steps. Projections repeated the empty state in the toolbar. | Give the new book one pair of actions and three short instructions. In Projections, ask for the missing prerequisite where the user can supply it. The calculator remains available. |
| Net worth and planning | Labels, figures and markers varied in weight and size. Fields beside each other used different heights. | Align amount columns and totals. Use the same field measurements for goal amounts and dates. Place Retirement inputs together and keep the result prominent. Give the figure priority over an optional miniature chart. |
| Expenses and Cash flow | Dense comparisons used slightly different gaps, dates and dividers. The month table did not spell out the full period behind a paged total. | Align related figures and comparison captions. Show the dates covered by the total. Keep bill and receipt amounts centred, with a shared currency prefix and errors beside the affected field. |
| Import review | Large coloured counts looked like summaries above a second set of choices. Category, status and decorative marks all used colour. | Pair each count with its filter on one line. Underline the current filter and expose its selection to assistive technology. Amber points to work left to do. Keep the review total and posting action in view. |
| Pay | Editable deductions, calculated taxes and decorative markers carried similar emphasis. | Blue names open editable items. Calculated lines use ordinary text. Household names follow the same rule and the detail disclosure has a full-width target. |
| Books, Settings and backups | First launch had its own pickers. Restore and import described the same file with different panels. A narrow book list squeezed names beside filenames. | Share pickers and the file preview. Preview the chosen book on first launch. Stack the filename under the name in narrow lists so actions remain reachable. |
| Navigation and status | Go to repeated a screen glyph on every child. Price refresh used a warning for several different outcomes. | Mark screens once and name each tab's parent. Pair refresh text with a distinct symbol for success, partial results, failure or cancellation. |
| Controls and elevation | Nested outlines, shadows and fully rounded buttons assigned similar weight to actions, tags and content. | Use flat cards and one-point rules. Reserve cast shadows for floating surfaces. A tinted destructive action opens a choice. Solid red identifies the action that commits it. |

## Interaction checks

- **Affordance and mapping** — Keep fixed tabs in reading order, use a plus for creation
  and a chevron for navigation. Put labels beside their values. Keep keyboard and pointer
  targets together, including the whole of each Overview summary.
- **Feedback and constraints** — Distinguish hover, press, focus and persistent selection.
  State the reason for an error in words. Keep actions in place when editing is unavailable.
  At minimum height, a long form scrolls inside its sheet while its footer stays reachable.
- **Reading effort** — Remove a label when the adjacent heading already answers it.
  Keep the date, scenario, sign, currency, next action and consequences of a destructive
  choice visible. Use hover help for secondary detail and include it in the accessible name.

## Verification

A source scan of literal gaps, padding and margins in `src` at `2a01b241` found 40 distinct
nonzero magnitudes and 758 off-scale calls. The same scan after the redesign finds seven
magnitudes and zero off-scale calls. Count either sign once and exclude flush edges.
The [guardrail](../../scripts/guardrails) checks new direct literals. Review computed
spacing separately. The pinned Rune kit owns the gap and caret room inside its editor.

[Theme tests](../../src/ui/theme_tests.rs) check a minimum 4.5:1 contrast for text and
financial colour pairs on the main surfaces, segment labels, and enabled button labels
at rest, on hover and when pressed, including the kit's white highlight.
[Geometry tests](../../src/ui/layout_tests.rs) check edges, equal targets and columns.
[Currency tests](../../src/ui/symbol_tests.rs)
type and undo a one-character and a three-character prefix in the real editors.

Review `overview`, `overview-month`, `overview-empty`, `widgets`, `expenses-add-invalid`
and `import-transactions` together with the main screens. Use both themes at 2× at
860 × 560, 1180 × 760 and 2316 × 1417. The [scene list](../scenes.md) names the
additional states, including locked, empty, loading, selected and failed operations.
