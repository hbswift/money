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

Every save encrypts the whole book again with a fresh nonce and replaces the file atomically
(temp file, fsync, rename), as plain books do. Setting or removing a password writes the new
form to a temp file and renames it over the old one, so no readable copy is left beside it;
if the write, the fsync or the rename fails, the temp file is removed.
Changing the password derives a new key from a new salt. Copies made earlier still open with
the old password; the app says so. An export of an encrypted book is encrypted with the same
key (a fresh nonce). An encrypted file that is imported keeps its password but not its key:
the new book's key is derived again from that password under a new salt, so the two books
share nothing (the Keychain's items are named by salt, and locking, deleting or re-keying one
must not touch the other's). The colour and the icon in an envelope are always the book's
own at that write: a changed or removed password and an export write the ones the book has,
and an imported book has the ones chosen for it in the dialog, as a plain import does.

A book this session has opened or made as encrypted is never written readable by a save or an
export, whatever is at its path (a file moved away in Finder changes nothing): without its
key the write is refused. Only removing the password writes it plain.

## This session's keys (`keys.rs`)

The store's thread holds the key of each book unlocked since the app started, with the time
of that unlock and the window it was given. The book on screen is locked by the app's own
timer (after saving it), by "Lock now", or by quitting. A book left in the background (the
app switched to another) is locked by the store when its time is up: its key is dropped the
next time the folder is listed or the book is opened, and its unlock window is deleted from
the Keychain with it, so it shows as locked and asks again even if the setting is made
longer afterwards.
Switching back inside the window opens it with the unlock time and window it had. Under
"every time the app opens" a key lasts until the app quits. "Lock now" and the timer give up
the key only when the book's file is there to show a lock screen for, and never while the
book's latest changes couldn't be saved (they would be lost): the book then stays open and
the app says why. The timer asks again a minute later, and whenever a save has been written.

## The key on this Mac (`vault.rs`)

What is remembered is the book's 32-byte key, never the password: the key opens this one
book and nothing else. It is kept in the Keychain through Rune's `rune::credentials` (a
generic-password item: `kSecClassGenericPassword` with a service and an account, no access
control object, not synchronizable). Two items per book, named by the book's salt:

- **the unlock window** (`local.money.app.unlocked`): the key, the time of the unlock, and the
  time it stops counting. Written after a successful unlock unless the setting is "every time
  the app opens"; deleted when it is found expired, on "Lock now", when the password is
  changed or removed (once the file has been rewritten: a change that fails leaves both items
  as they were), and when the book is moved to the Trash (locked or not: the salt is read
  from its file first). The time to lock is this Mac's setting (12 hours unless changed); the
  item is honoured until `unlock time + min(setting then, setting now)`, so shortening the
  setting takes effect at once and lengthening it from the next unlock.
- **Touch ID** (`local.money.app.touch-id`): the key, kept until the password changes, "Lock
  now", or the book is deleted. The app checks that the item is there (which is how it knows
  to show "Unlock with Touch ID": the item is the app's to read at any time, see below), asks
  for a fingerprint (LocalAuthentication, biometrics only), and reads the item again and uses
  the key only once the fingerprint is given. After "Lock now" the password opens the book
  and the offer of Touch ID is made again, as the first time on this Mac.

Both hold the Mac's hardware UUID beside the key and are ignored (and deleted) on a Mac with
another one, so a Keychain carried to a new Mac by Migration Assistant or a backup doesn't
unlock anything there: the password is asked for.

### What this does and doesn't keep to the owner's rules

- *A plain generic-password item, never wrapped by a Secure Enclave key pair.* Kept: the
  item has no `SecAccessControl`, and the app never creates a key pair. The key is not
  protected by elliptic-curve cryptography anywhere in this design.
- *Never syncs to iCloud Keychain.* Kept: the item is not synchronizable and lives in the
  login keychain (the app is ad-hoc signed, has no keychain entitlement, and so cannot reach
  the iCloud-synced data-protection keychain at all).
- *This device only.* Kept by the app, not by the Keychain: `kSecAttrAccessible…ThisDeviceOnly`
  exists only in the data-protection keychain, which needs a Developer ID signature and a
  keychain-access-group entitlement the build doesn't have. Hence the hardware UUID check.
- *Released by a fingerprint.* The weaker alternative in TODO.md: an ordinary item, with the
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

## Not verified

Nothing here has run on a Mac. Never exercised against the real thing: the Keychain items
(Rune's Keychain backend says the same of itself), the Touch ID prompt (`osascript` calling
LocalAuthentication, so the sheet names `osascript`), the hardware UUID lookup (`ioreg`), and
whether 1Password recognises the password fields in a Rune window. The encryption itself, the
file format, the wrong-password / damaged distinction, the unlock window's arithmetic and
every flow in the app are tested on Linux with an in-memory credential store and a scripted
fingerprint.
