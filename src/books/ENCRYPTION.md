# How a book is encrypted

Written before the code (`crypt.rs`, `vault.rs`), which is built to it. A book with no password
is a plain JSON file, exactly as before. A book with a password is the envelope below.

## The scheme

1. **Password to key: Argon2id** (RFC 9106), version 0x13, with
   - memory 64 MiB (`m = 65536` KiB), 3 passes (`t = 3`), 1 lane (`p = 1`),
   - a 16-byte salt from the operating system's random source, new whenever a password is set
     or changed,
   - a 32-byte output, used directly as the AES-256 key. The password itself is never stored.

   These are RFC 9106's "second recommended" memory and pass counts with one lane (the `argon2`
   crate runs lanes one after another, so more lanes would cost the owner time and an attacker
   with real parallelism nothing). The parameters are written in the file, so they can be
   raised later without a format change. A file is refused if it asks for more than 1 GiB or
   16 passes or 8 lanes, or less than 8 MiB or 1 pass (tests alone may make weaker files).

2. **Key to ciphertext: AES-256-GCM** over the book's JSON, with
   - a 12-byte nonce from the operating system's random source, **new for every save**. With
     random 96-bit nonces the chance of ever repeating one under a key stays below 2⁻³² for
     four billion saves; a book saved once a second for a century makes about 2³² of them. A
     new key (a changed password) starts the count again.
   - the 16-byte tag appended to the ciphertext,
   - the **header as associated data**: the exact bytes
     `money-encrypted:1|icon=<icon>|argon2id|19|<m>|<t>|<p>|<salt, base64>|aes-256-gcm|<colour>`.
     Changing the format version, the icon, any KDF parameter, the salt, the cipher name or
     the colour makes decryption fail. The nonce is authenticated by GCM itself.
     A file with no `icon` (see below) has the same header without the `icon=<icon>|` part,
     which is the header from before books had icons. The icon is named second, where such a
     file has `argon2id`, so no header with an icon is also the header of a file without
     one: an icon can't be taken out of a file, or tucked into the colour's text, with the
     header's bytes left as they were.

3. **Nothing public-key.** No key pair, no key agreement, no signature. Argon2id and
   AES-256 keep a 256-bit key against Grover's search; there is nothing for Shor's algorithm
   to attack. ML-KEM would be added (as a new envelope version) only when a book is shared
   with another person or Mac.

## The file

One JSON object, so a book is still one `.json` file:

```json
{
  "money_encrypted": 1,
  "kdf": { "name": "argon2id", "version": 19, "m_kib": 65536, "t": 3, "p": 1, "salt": "<base64, 16 bytes>" },
  "cipher": "aes-256-gcm",
  "color": "violet",
  "icon": "piggy-bank",
  "nonce": "<base64, 12 bytes>",
  "ciphertext": "<base64: AES-256-GCM of the book's JSON, tag last>",
  "check": "<hex SHA-256 of the header as authenticated, the nonce and the ciphertext (see `check` below)>"
}
```

- `money_encrypted` is the envelope's format version. A larger number than this build knows
  is "from a newer Money": opening it gives the rule for any file from a newer version (it is
  renamed to a `.corrupt-<time>` copy, never changed or overwritten, and the app says so).
- `color` and `icon` are the only things about the book that are readable without the
  password (with its file name): a locked book shows its name on its own tile, in its colour
  with its icon, in the switcher, in Settings and on its lock screen (the owner's call for
  the icon, December 2026: the same as the colour). Both say whose book it is and nothing of
  what is in it; both are authenticated, and both are written again from the book on every
  save, so they are never out of step with it. Each is one of six words; a word this build
  doesn't know (a later Money's) reads as the default (blue, the book) and the file still
  opens.
- `icon` was added after the first envelopes. Every envelope written now has it. One
  without it reads as the book icon and opens as it always did (its header has no icon
  part). An `icon` containing `|`, the header's separator, is damage.
- `check` is **not** security: it is a plain SHA-256 over the associated-data string, the
  nonce and the ciphertext (the last two as their base64 text, as in the file), each of the
  three followed by one zero byte, so that damage (a cut-short download, a bad disk) can be told from
  a wrong password. If `check` doesn't match, the file is damaged and gets the corrupt-file
  rule (`.corrupt-<time>` copy, never overwritten). If `check` matches and decryption fails,
  the password is wrong: said under the field, nothing renamed, no counter or lock-out.
  Someone who alters the file and recomputes `check` gets "wrong password" for the right
  password: they can deny access but learn and forge nothing (GCM's tag is what protects the
  contents). A file that decrypts but holds something other than a Money book is damaged.

## Writing

Every save encrypts the whole book again with a fresh nonce. The store syncs and
verifies the staged file, checks the old file against the opened revision and atomically
exchanges the two. It checks the displaced file before deleting it. Password changes use
the same checks. An interrupted exchange can leave a hidden `.exchange` file, potentially
readable during a password change. Startup identifies it for inspection because it could
also contain an outside edit. An unconfirmed save keeps normal close and quit pending.
A separate recovery file requires the open book’s key and is checked before quitting.

If Money cannot read the backup catalog, it stops before encrypting a plain book.
Otherwise its readable copy could end up in a deleted book’s history under a reused name.
When earlier copies might be readable, the decision to keep or remove them survives
a lock. Money remembers the book name and salt ID in this Mac’s preferences, then
checks that history again after unlocking. An incomplete check warns that copies may
still be readable and offers a new check before any removal.

Changing the password derives a new key from a new salt. Copies made earlier still open with
the old password; the app says so. An export of an encrypted book is encrypted with the same
key (a fresh nonce). An encrypted file that is imported keeps its password but not its key:
the new book's key is derived again from that password under a new salt, so the two books
share nothing (the Keychain's items are named by salt, and locking, deleting or re-keying one
must not touch the other's). The colour and the icon in an envelope are always the book's
own at that write: a changed or removed password and an export write the ones the book has,
and an imported book keeps the ones in the file it came from (read from its envelope and
shown on the import preview before the password is given), as a plain import does.

A book this session has opened or made as encrypted is never written readable by a save or an
export, whatever is at its path (a file moved away in Finder changes nothing): without its
key the write is refused. Only removing the password writes it plain.

## Receipts

A book's receipts are files of their own in the folder beside it. In a book with a password each
is encrypted separately, **under a random 32-byte key of its own kept in the book**, in the entry
that lists the file (`Bill::files[].key`, base64). The book's envelope protects those keys, so:

- changing the password rewrites no file;
- an old password with an old backup opens exactly the files that backup lists;
- a file's key is used for one file, written once, so its nonce can't repeat under it.

The file is `<32 hex digits>.enc`, holding:

| Bytes | What |
| ---: | --- |
| 16 | `money-receipt:1` and a line feed: the format and its version |
| 12 | the nonce, from the operating system's random source |
| the rest | AES-256-GCM of the file exactly as it was added, the 16-byte tag last |

The associated data is those first 16 bytes and the file's 32 digits, so one encrypted file can't
be put in another's place. A file that doesn't open is damaged: there is no wrong password to
tell it from. The book also keeps the SHA-256 of the file as it was added and checks it after
decrypting. What is readable without the password is how many files there are, their sizes and
their dates on disk, never their names, types or bills.

Setting a password writes an encrypted copy of every file under a new name, saves the book with
the new names and keys in one exchange, and then removes the readable ones; removing it is the
reverse. A note of both lists, and of the SHA-256 of the book's file before and after, is in the
folder meanwhile, so the next start finishes what a crash cut short, without the password. (A file
it doesn't recognise in the book's place waits until the book is opened.) The steps and each crash point are in
[receipts](../../docs/choices/receipts.md). Readable receipts kept with earlier backups are
counted in "Remove readable backups?" and go with them. A readable receipt that comes back to a
protected book (its folder was away when the password was set) is encrypted when Money sees it, and one no bill lists is taken out of the folder.
In a book with a password such a file never goes anywhere readable: its copy in the history, in the
extra folder or beside an exported book is a **twin**, in the format above, under the file's own
digits and the key SHA-256(`money-receipt-twin:1`, a line feed, the file's SHA-256 in hex). That
checksum is only in a book that lists the file, so the twin is as safe as that book; someone who
already has the very same file could confirm that it is the same. An imported book's files are decrypted in memory and encrypted again under new keys.

Previews are drawn in memory and never cached on disk. They go, with the bytes they came from,
when the book locks, closes or is switched. "Save a copy" and "Export receipts" are the only ways a readable copy
leaves a protected book, and both say so.

## Inactivity and this session’s keys

A protected book has its own clock. The duration is a Mac preference, initially 12 hours.
An explicit unlock or password setup starts the clock. Before dispatching a keystroke,
menu command, click, scroll or text composition, Money checks the deadline. An event at
or after the deadline cannot extend it. Earlier input moves only this book’s deadline.
For example, with 15 minutes selected, an interaction at 9:14 moves a 9:15 deadline
to 9:29. Moving the pointer, redrawing, autosaving and receiving replies do nothing.

The store keeps each key with its last activity time. Switching books leaves that time
running. A replaceable Rune wake covers the earliest expiry, including a background
book while a plain book is on screen. A change of duration applies immediately to
still-open books. The store checks old and new deadlines in order. A remembered
book that hasn’t been opened this session keeps its saved deadline as an upper
bound. A clock reading earlier than a timed book’s last activity also ends its
window, so turning the clock back can’t extend it. “Every time the app
opens” keeps keys only for this session and has no inactivity countdown.

While Money is running, a Mac screen lock, sleep or inactive user session revokes
automatic unlocks for every book, even one that hasn’t been opened since launch.
The store removes background keys and clears the unlock-window service. A generation
in this Mac’s preferences also invalidates earlier items if the Keychain refused
deletion. The same preference records which older activity times had already expired
when the duration changed. Waking or unlocking the Mac never grants access by itself.

Money hides the page while saving and locking. If the latest edits cannot be saved
or the file has gone missing, Money keeps the book open, keeps the key for encrypted
saves and explains why. Automatic locks retry after a successful save or one minute.
“Lock now” uses the same save check. A confirmed lock shows “Locked” in the switcher
and Settings. Before Money checks a remembered unlock, it shows “Protected”. Neither
state discloses a balance or contributes to the combined figure.

Once a book's lock screen has been shown, only its password or a fingerprint opens it,
in this session and after a relaunch or an update, whatever the reason it was shown.
Not every reason removes the unlock window: when the Mac's hardware UUID or the item
itself couldn't be read, the item stays in the Keychain and could be used again at the
next launch. So showing the lock screen records the book's salt as blocked in this
Mac's preferences: in the background as it appears, and again at quit. A crash in the
moment before the first of those writes finishes can lose it. Money checks that record
before any remembered unlock. Unlocking clears it, and the new window works as usual. The record
also covers an item the Keychain wouldn't delete, a quit with a verified recovery copy
while the store is still trying to lock the original, and a copy of the book made in
Finder, which shares its salt: locking either one blocks the remembered unlock of both,
and unlocking either one allows it again. A blocked item opens nothing, but can stay in
the Keychain until the book is next unlocked, locked or deleted. If the unlock
can't write a new item (no UUID), the old one counts again until its own deadline.
A book only listed as "Protected" isn't blocked. Other books keep their own deadlines.

## The key on this Mac (`vault.rs`)

What is remembered is the book's 32-byte key, never the password: the key opens this one
book and nothing else. It is kept in the Keychain through Rune's `rune::credentials` (a
generic-password item: `kSecClassGenericPassword` with a service and an account, no access
control object, not synchronizable). Two items per book, named by the book's salt:

- **The unlock window** (`local.money.app.unlocked`) holds the key, the last activity time,
  its deadline and the generation. The store thread handles Keychain work, including
  opening the last book on launch. It writes a window on explicit unlock, then batches
  input changes in memory until a flush, duration change or quit. Relaunch can use only
  the time left at the recorded deadline. A crash before a flush can result in an earlier
  prompt. Money deletes the item on expiry, manual lock, password change or removal,
  or deletion of the book. The log records a remembered unlock only after the book opens.
- **Touch ID** (`local.money.app.touch-id`): the key, kept from when Touch ID is turned on
  for the book (the one-time offer's "Use Touch ID", or Settings' switch; either asks for a
  fingerprint first, so it is known to work on this Mac before it is relied on) until it is
  turned off in Settings, the password is removed, or the book is deleted. A changed
  password moves it to the new key (the current password has just been given). "Lock now"
  and the unlock window running out leave it: they forget the window's item only, and a
  fingerprint opens the book again. The app checks that the item is there (which is how it
  knows to show "Unlock with Touch ID": the item is the app's to read at any time, see
  below), asks for a fingerprint (LocalAuthentication, biometrics only, called from the
  app's own process: `touch_id.rs`), and reads the item again and uses the key only once the
  fingerprint is given. It asks when "Unlock with Touch ID" is pressed, and once by itself
  when the app starts on a locked book a fingerprint opens (never the moment a book is
  locked). The offer is made once per book per Mac, whatever is answered, and
  never again. This Mac remembers the offer by salt and carries it across a password
  change. While the password is removed the book has no salt, so only its name tracks
  the offer. Money follows its own renames and forgets that name on deletion or reuse.
  Renaming or replacing a plain file in Finder can affect the offer. This record never
  authorizes an unlock.

Both hold the Mac's hardware UUID beside the key and are ignored (and deleted) on a Mac with
another one, so a Keychain carried to a new Mac by Migration Assistant or a backup doesn't
unlock anything there: the password is asked for.

An ad-hoc signed build has no identity to the Keychain but its own hash. The items above
are the app's to read without a prompt only for the build that wrote them: a newer build
asks macOS for them, macOS asks the person for the login keychain's password ("Always
Allow" lasts until the next build), and if that is declined the item reads as absent: the
book asks for its password, and Touch ID shows as off until it is turned on again. Nothing
is lost either way (the password always opens the book). Releases have a Developer ID signature,
which should end it; that hasn't been seen on a Mac yet. Keychain errors, writes, deletions, successful remembered opens and Touch ID answers
appear in the app's log (`src/log.rs`), without the key,
the salt or what an item holds.

### What this does and doesn't keep to the owner's rules

- *A plain generic-password item, never wrapped by a Secure Enclave key pair.* Kept: the
  item has no `SecAccessControl`, and the app never creates a key pair. The key is not
  protected by elliptic-curve cryptography anywhere in this design.
- *Never syncs to iCloud Keychain.* Kept: the item is not synchronizable and lives in the
  login keychain (the app has no keychain entitlement, and so cannot reach
  the iCloud-synced data-protection keychain at all).
- *This device only.* Kept by the app, not by the Keychain: `kSecAttrAccessible…ThisDeviceOnly`
  exists only in the data-protection keychain, which needs a
  keychain-access-group entitlement the app doesn't have. Hence the hardware UUID check.
- *Released by a fingerprint.* The weaker of two ways considered: an ordinary item, with the
  app asking for Touch ID before using it. A Keychain item that only Touch ID can release
  needs `SecAccessControl` with a biometric constraint, which needs the same entitlements and
  is bound to Secure Enclave keys. So the fingerprint is the app's own check, not the
  Keychain's: another program running as this user that reads the login keychain item is
  stopped by the Keychain's per-application access prompt, not by Touch ID.
- *The file is unchanged by all of this.* A stolen copy of the book is exactly as hard to
  open with the window and Touch ID as without.
- What the window costs is not quantum: while it lasts, anyone using the Mac as this user
  can open the book.

## Libraries

| Crate | Version | Use | Audit |
| --- | --- | --- | --- |
| `argon2` (RustCrypto) | 0.5 | Argon2id | No independent audit that I know of. Widely used; tested here against RFC 9106's test vector. |
| `aes-gcm` (RustCrypto) | 0.10 | AES-256-GCM | The crate was audited by NCC Group (2020, no significant findings). |
| `aes`, `ghash` (RustCrypto) | via `aes-gcm` | block cipher, GHASH | Part of the same audit; constant-time software and hardware AES. |
| `sha2` (RustCrypto) | 0.10 | the `check` field | No independent audit that I know of; not security-relevant here. |
| `getrandom` | 0.3 | salt and nonce from the OS | Thin wrapper over `getentropy`/`getrandom`. |
| `zeroize` | 1 | wiping keys and passwords in memory | Best effort; copies the OS or the UI toolkit make are out of reach. |
| `base64` | 0.22 | text form of salt, nonce, ciphertext | Not security-relevant. |

The audit statuses are from memory and should be confirmed before relying on them.

## Mac verification

Build 317’s Mac log recorded successful Touch ID setup. The system sheet and
cancellation, fingerprint unlock, sleep, screen lock, wake and relaunch need a fresh
Mac pass with this build. Linux tests use in-memory credentials, a controlled clock
and scripted fingerprints. See QA.md, N-09 through N-17.

1Password: the password fields are secure text fields to macOS
accessibility (role text field, subrole secure text field, named, focusable, settable:
`books/password_a11y_tests.rs`), which is what its Universal Autofill looks for, but since
1Password 8.7.1 it also checks the app's code signature and refuses an ad-hoc signed app.
Releases have a Developer ID signature, so it may fill them (not tried on a Mac yet); Quick Access
or Copy, and Paste, always work. The encryption itself, the
file format, the wrong-password / damaged distinction, the unlock window's arithmetic and
every flow in the app are tested on Linux with an in-memory credential store and a scripted
fingerprint.
