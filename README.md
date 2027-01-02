<div align="center">

<img src="assets/Money-128.png" width="96" alt="">

# Money

**A calm, private home for your finances on the Mac.**

Net worth, bills, income and what comes next, in an app with no account, no subscription and no
bank logins. Your data stays in a file on your Mac.

</div>

> [!WARNING]
> **Money is still early: backward compatibility isn't promised before 1.0.** Today a new version
> opens the books you already have. An older version can't edit a book that a newer one has saved,
> so going back may not work. Keep a backup before you update.

<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/overview-dark.png">
  <img src="docs/images/overview-light.png" width="840" alt="Money's Overview: net worth over time, this year's spending, a ten-year projection and the latest bills">
</picture>

</div>

## What it does

- **Net worth.** Update your balances when you like, and Money keeps the history: what you own, what
  you owe, when each balance was last updated, and how much of a change came from saving, paying
  down debt or growth.
- **Expenses.** Log bills one by one, then see them by month, category and payee, against last year
  and against your budgets. See what pushed spending up or down, and follow one category or payee
  over time. Money can remind you of the bills that come round. Attach receipts to a bill, then pull
  up every one for a tag and export them together.
- **Cash flow.** Record income by hand or on a schedule, see paydays and bills on a calendar, and see
  what you kept each month and what the next twelve could look like.
- **Projections.** Compare scenarios up to 40 years out, try dated events such as a renovation or
  months off work against them, set goals, and switch to today's money to take inflation out. Save a
  forecast, and see later how close it came.
- **Pay.** Go from salary to take-home, with US federal and state income tax worked out if you want
  it. Try another salary, a raise or a bonus.
- **Retirement.** See whether your savings last, and the earliest age at which they would.

| | |
| --- | --- |
| ![Net worth: liquid, investable and total, with assets by class](docs/images/net-worth.png) | ![Expenses: spending by month and by category](docs/images/expenses.png) |
| ![Projections: three scenarios over ten years](docs/images/projections.png) | ![Retirement: savings by age, before and after retiring](docs/images/retirement.png) |

*The figures in these pictures are made up.*

## Install

You need a Mac with Apple silicon (M1 or later) and macOS 13 or later. Intel Macs aren't supported.

1. Download the `.dmg` from the [latest release](https://github.com/hbswift/money/releases/latest).
2. Open it and drag **Money** to **Applications**.
3. Open Money. The first time, macOS asks whether to open an app from the internet: choose **Open**.
   Money is signed, and notarized by Apple.

Money looks for a new version each time it opens. It downloads one only when you ask, and
installs it only when you choose **Restart and install**.

### Check your download

macOS checks Money for you when you open it. To check the `.dmg` yourself first, run this in
Terminal, with the name of the file you downloaded:

```sh
spctl -a -vv -t open --context context:primary-signature ~/Downloads/Money-0.4.0.dmg
```

It should say `accepted` and `source=Notarized Developer ID`. GitHub also shows each file's SHA-256
on the [release page](https://github.com/hbswift/money/releases), and `shasum -a 256` followed by the
file's path prints yours to compare. Updates are signed too: Money refuses one that isn't.

## Getting started

1. **Name your first book.** A book is one complete set of finances. Make another for a partner, a
   parent or a business: books share nothing.
2. **Add your accounts**, from checking to the mortgage, with today's balances.
3. **Log a few bills** with ⌘N.
4. **Come back about once a month** and press ⌘U to update your balances. The charts take shape
   from the second time on.

⌘K goes to any screen, and ⌘1 to ⌘7 open them in order.

## Your data is yours

- **It stays on your Mac.** Each book is one file in `~/Library/Application Support/Money/Books/`,
  with a folder beside it for its receipts. There is no server, no analytics and no sign-up.
- **You can hide the amounts.** Press ⇧⌘H before you share your screen, and every amount and chart is
  hidden until you show them again.
- **You can lock it.** Give a book a password and its file is encrypted (AES-256-GCM, with the key
  made from your password by Argon2id). Touch ID can open it too. **A forgotten password can't be
  recovered.** A book without a password is a plain, readable file.
- **It keeps backups.** Money saves earlier versions on this Mac by itself. You can add a second
  folder, such as one in iCloud Drive or on another disk.
- **You can take it with you.** Export a book as a file, or bills and balances as CSV.

Money goes online for two things only:

| When | Where | What is sent |
| --- | --- | --- |
| Once each time Money opens, and when you check for or download an update | GitHub | Money's version number |
| When you press **Refresh prices**, in a book where you turned prices on | Yahoo Finance and CoinGecko | The tickers and coins you hold, and the book's currency. Never amounts |

As with any connection, those services can see your internet address.

## Good to know

- Money doesn't connect to banks. You enter transactions by hand or import CSV files you choose
  from your Mac; nothing is posted until you review and confirm it.
- Income tax tables cover the United States only. In other countries, type your own tax lines.
- A book uses one currency, chosen from thirty. Money doesn't convert between them.
- Projections, pay and retirement figures are estimates, not financial or tax advice.

## Help

Found a problem or have an idea? [Open an issue](https://github.com/hbswift/money/issues). Please
don't attach a book or a screenshot with real figures. **Settings → This Mac → Copy log** can help;
read it before you post it, because it names your books, files and folders.

## Build it yourself

Money is written in Rust with [Rune](https://github.com/anomalyco/rune), a native, GPU-drawn UI
framework. On a Mac with Rust 1.99.1:

```sh
git clone https://github.com/hbswift/money.git
cd money
MONEY_DATA_DIR=/tmp/money-dev cargo run
```

`MONEY_DATA_DIR` keeps a development copy away from your real books.

On Linux, `./dev` runs the same commands in a container (it needs Docker, and builds its image the
first time):

```sh
./dev cargo test                    # unit and headless UI tests
./dev cargo clippy --all-targets    # lints
packaging/build-mac.sh              # the .dmg and .zip, into dist/
```

[AGENTS.md](AGENTS.md) has the working rules and links to the product spec, the architecture and
everything else in `docs/`. [QA.md](QA.md) is a checklist for trying a build on a real Mac.

## License

Money is open source under the [MIT License](LICENSE). It includes the Inter typeface, which has its
own [license](assets/Inter-LICENSE.txt).
