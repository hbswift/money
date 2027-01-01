use super::*;

const BOOK: &[u8] = br#"{"version":1,"accounts":[],"note":"the quick brown fox"}"#;

fn lock(password: &str) -> Lock {
    Lock::with_cost(password, Cost::TEST).unwrap_or_else(|e| panic!("{e}"))
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap_or_else(|e| panic!("{e}"))
}

/// RFC 9106, section 5.3: the Argon2id test vector, through the same crate the key is derived
/// with (the vector has a secret and associated data, which Money doesn't use).
#[test]
fn argon2id_matches_the_rfc_9106_test_vector() {
    let mut params = argon2::ParamsBuilder::new();
    params.m_cost(32).t_cost(3).p_cost(4).output_len(32).data(argon2::AssociatedData::new(&[4u8; 12]).unwrap_or_else(|e| panic!("{e}")));
    let params = params.build().unwrap_or_else(|e| panic!("{e}"));
    let a = Argon2::new_with_secret(&[3u8; 8], Algorithm::Argon2id, Version::V0x13, params).unwrap_or_else(|e| panic!("{e}"));
    let mut out = [0u8; 32];
    a.hash_password_into(&[1u8; 32], &[2u8; 16], &mut out).unwrap_or_else(|e| panic!("{e}"));
    let hex: String = out.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(hex, "0d640df58d78766c08c037a34a8b53c9d01ef0452d75b65eb52520e96b01e659");
}

#[test]
fn a_book_comes_back_with_its_password_and_with_the_remembered_key() {
    let l = lock("correct horse");
    let file = seal(BOOK, &l, BookColor::Violet, Default::default()).unwrap_or_else(|e| panic!("{e}"));
    let is_envelope = |bytes: &[u8]| crate::books::sniff::top(bytes).ok().flatten().is_some_and(|t| t.envelope);
    assert!(is_envelope(&file) && !is_envelope(BOOK));
    let shown = text(&file);
    assert!(!shown.contains("quick brown fox") && !shown.contains("correct horse"), "nothing readable but the header");
    assert!(shown.contains("\"color\": \"violet\"") && shown.contains("\"m_kib\": 64"));
    let e = Envelope::parse(&file).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!((e.color, e.cost, e.salt), (BookColor::Violet, Cost::TEST, l.salt));
    let (plain, again) = e.open("correct horse").unwrap_or_else(|_| panic!("the right password"));
    assert_eq!(plain, BOOK);
    assert!(again == l, "the same key comes out of the same password and salt");
    assert_eq!(e.open_with(&l).unwrap_or_else(|_| panic!("the key")), BOOK);
    assert!(l.is_password("correct horse") && !l.is_password("Correct horse"));
    assert!(!format!("{l:?}").contains(&format!("{:?}", l.key_bytes())), "Debug never prints the key");
}

#[test]
fn a_wrong_password_is_never_taken_for_damage_and_damage_never_for_a_wrong_password() {
    let l = lock("right");
    let file = seal(BOOK, &l, BookColor::Blue, Default::default()).unwrap_or_else(|e| panic!("{e}"));
    let e = Envelope::parse(&file).unwrap_or_else(|e| panic!("{e:?}"));
    // The file is whole: a wrong password (or another book's key) is just that.
    assert_eq!(e.open("wrong").err(), Some(WrongKey));
    assert_eq!(e.open("").err(), Some(WrongKey));
    assert_eq!(e.open_with(&lock("right")).err(), Some(WrongKey), "another salt, another key");
    // Damage anywhere is seen before any password is tried.
    let s = text(&file);
    let damaged = |bytes: &[u8]| matches!(Envelope::parse(bytes), Err(EnvelopeError::Damaged(_)));
    assert!(damaged(&s.as_bytes()[..s.len() / 2]), "cut short");
    let field = |name: &str| {
        let at = s.find(&format!("\"{name}\": \"")).unwrap_or_else(|| panic!("{name}")) + name.len() + 5;
        let mut b = s.clone().into_bytes();
        b[at + 3] = if b[at + 3] == b'A' { b'B' } else { b'A' };
        b
    };
    for name in ["ciphertext", "nonce", "salt", "check"] {
        assert!(damaged(&field(name)), "one character of {name} changed");
    }
    assert!(damaged(s.replace("\"t\": 1", "\"t\": 2").as_bytes()), "a KDF setting changed");
    assert!(damaged(s.replace("violet", "blue").replace("\"color\": \"blue\"", "\"color\": \"rose\"").as_bytes()), "the colour changed");
    assert!(damaged(br#"{"money_encrypted": 1}"#) && damaged(br#"{"money_encrypted": "x"}"#));
    assert_eq!(Envelope::parse(s.replace("\"money_encrypted\": 1", "\"money_encrypted\": 2").as_bytes()).err(), Some(EnvelopeError::Newer(2)));
}

/// Someone who edits the header and recomputes the checksum gets nowhere: the header is
/// authenticated by the cipher, so the right password stops working (and nothing is learned).
#[test]
fn the_header_is_authenticated_not_just_checksummed() {
    let l = lock("right");
    let file = seal(BOOK, &l, BookColor::Violet, Default::default()).unwrap_or_else(|e| panic!("{e}"));
    let mut v: serde_json::Value = serde_json::from_slice(&file).unwrap_or_else(|e| panic!("{e}"));
    v["color"] = "rose".into();
    let aad = associated(Cost::TEST, v["kdf"]["salt"].as_str().unwrap_or(""), "rose", Some("book"));
    v["check"] = check_of(&aad, v["nonce"].as_str().unwrap_or(""), v["ciphertext"].as_str().unwrap_or("")).into();
    let forged = serde_json::to_vec(&v).unwrap_or_default();
    let e = Envelope::parse(&forged).unwrap_or_else(|e| panic!("it passes the checksum: {e:?}"));
    assert_eq!(e.color, BookColor::Rose);
    assert_eq!(e.open("right").err(), Some(WrongKey));
    assert_eq!(e.open_with(&l).err(), Some(WrongKey));
}

#[test]
fn every_save_has_a_fresh_nonce_and_every_password_a_fresh_salt() {
    let l = lock("pw");
    let files: Vec<serde_json::Value> = (0..40).map(|_| serde_json::from_slice(&seal(BOOK, &l, BookColor::Blue, Default::default()).unwrap_or_default()).unwrap_or_default()).collect();
    let mut nonces: Vec<&str> = files.iter().filter_map(|f| f["nonce"].as_str()).collect();
    nonces.sort_unstable();
    nonces.dedup();
    assert_eq!(nonces.len(), 40, "never the same nonce twice");
    assert!(files.windows(2).all(|w| w[0]["ciphertext"] != w[1]["ciphertext"]));
    assert!(files.iter().all(|f| f["kdf"]["salt"] == files[0]["kdf"]["salt"]), "the salt belongs to the password, not the save");
    assert_ne!(lock("pw").salt, lock("pw").salt);
    assert!(lock("pw") != lock("pw"), "so the same password gives another key each time it is set");
}

#[test]
fn hostile_settings_are_refused_and_the_standard_ones_work() {
    assert!(Cost::STANDARD.acceptable() && Cost::TEST.acceptable());
    for bad in [Cost { m_kib: 4, t: 1, p: 1 }, Cost { m_kib: 4 * 1024 * 1024, t: 3, p: 1 }, Cost { m_kib: 65_536, t: 0, p: 1 }, Cost { m_kib: 65_536, t: 99, p: 1 }, Cost { m_kib: 65_536, t: 3, p: 64 }] {
        assert!(!bad.acceptable(), "{bad:?}");
    }
    assert_eq!(Cost::STANDARD, Cost { m_kib: 65_536, t: 3, p: 1 }, "64 MiB, 3 passes, 1 lane, as ENCRYPTION.md says");
    // One real derivation at the standard cost, end to end.
    let l = Lock::new("a real password").unwrap_or_else(|e| panic!("{e}"));
    let file = seal(BOOK, &l, BookColor::Teal, Default::default()).unwrap_or_else(|e| panic!("{e}"));
    let e = Envelope::parse(&file).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(e.open("a real password").map(|(p, _)| p).ok().as_deref(), Some(BOOK));
    assert_eq!(l.key_bytes().len(), 32);
}

/// An envelope as another Money would write it: with no `icon` (before books had icons, the
/// header without one), or with one this Money doesn't know.
fn sealed_as(l: &Lock, color: &str, icon: Option<&str>) -> Vec<u8> {
    let nonce = [7u8; NONCE_LEN];
    let salt = l.salt_id();
    let aad = associated(l.cost, &salt, color, icon);
    let cipher = Aes256Gcm::new_from_slice(l.key_bytes()).unwrap_or_else(|e| panic!("{e}"));
    let sealed = cipher.encrypt(Nonce::from_slice(&nonce), Payload { msg: BOOK, aad: aad.as_bytes() }).unwrap_or_else(|e| panic!("{e}"));
    let (nonce, ciphertext) = (B64.encode(nonce), B64.encode(sealed));
    let file = File {
        money_encrypted: FORMAT,
        kdf: KdfFile { name: KDF_NAME.into(), version: ARGON2_VERSION, m_kib: l.cost.m_kib, t: l.cost.t, p: l.cost.p, salt },
        cipher: CIPHER_NAME.into(),
        check: check_of(&aad, &nonce, &ciphertext),
        color: color.to_owned(),
        icon: icon.map(str::to_owned),
        nonce,
        ciphertext,
    };
    serde_json::to_vec_pretty(&file).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn the_icon_is_readable_while_locked_and_authenticated_like_the_colour() {
    let l = lock("right");
    for icon in BookIcon::ALL {
        let file = seal(BOOK, &l, BookColor::Violet, icon).unwrap_or_else(|e| panic!("{e}"));
        assert!(text(&file).contains(&format!("\"icon\": \"{}\"", icon.id())), "written beside the colour");
        let e = Envelope::parse(&file).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!((e.icon, e.color), (icon, BookColor::Violet), "read without the password");
        assert_eq!(e.open("right").map(|(p, _)| p).ok().as_deref(), Some(BOOK));
    }
    let file = seal(BOOK, &l, BookColor::Violet, BookIcon::PiggyBank).unwrap_or_else(|e| panic!("{e}"));
    let s = text(&file);
    let damaged = |bytes: &[u8]| matches!(Envelope::parse(bytes), Err(EnvelopeError::Damaged(_)));
    assert!(damaged(s.replace("piggy-bank", "star").as_bytes()), "the icon changed");
    // Changed with the checksum recomputed, it passes for whole but no longer opens: the icon
    // is in what the cipher authenticates.
    let forge = |change: &dyn Fn(&mut serde_json::Value) -> (String, Option<String>)| {
        let mut v: serde_json::Value = serde_json::from_slice(&file).unwrap_or_else(|e| panic!("{e}"));
        let (color, icon) = change(&mut v);
        let aad = associated(Cost::TEST, v["kdf"]["salt"].as_str().unwrap_or(""), &color, icon.as_deref());
        v["check"] = check_of(&aad, v["nonce"].as_str().unwrap_or(""), v["ciphertext"].as_str().unwrap_or("")).into();
        serde_json::to_vec(&v).unwrap_or_default()
    };
    let another = forge(&|v| {
        v["icon"] = "star".into();
        ("violet".into(), Some("star".into()))
    });
    let e = Envelope::parse(&another).unwrap_or_else(|e| panic!("it passes the checksum: {e:?}"));
    assert_eq!(e.icon, BookIcon::Star);
    assert_eq!((e.open("right").err(), e.open_with(&l).err()), (Some(WrongKey), Some(WrongKey)));
    // Taken out altogether (to show the default), the same; and it can't be hidden in the
    // colour's text to keep the header's bytes, because an icon is named before the KDF.
    let removed = forge(&|v| {
        v.as_object_mut().map(|o| o.remove("icon"));
        ("violet".into(), None)
    });
    let e = Envelope::parse(&removed).unwrap_or_else(|e| panic!("it passes the checksum: {e:?}"));
    assert_eq!((e.icon, e.open("right").err()), (BookIcon::Book, Some(WrongKey)));
    for hidden in ["violet|piggy-bank", "violet|icon=piggy-bank", "icon=piggy-bank|violet"] {
        let moved = forge(&|v| {
            v.as_object_mut().map(|o| o.remove("icon"));
            v["color"] = hidden.into();
            (hidden.to_owned(), None)
        });
        let e = Envelope::parse(&moved).unwrap_or_else(|e| panic!("it passes the checksum: {e:?}"));
        assert_eq!(e.open("right").err(), Some(WrongKey), "{hidden}");
    }
    // An icon is one word: a separator in it is damage, whatever the checksum says.
    let split = forge(&|v| {
        v["icon"] = "star|argon2id".into();
        ("violet".into(), Some("star|argon2id".into()))
    });
    assert!(damaged(&split));
}

#[test]
fn an_envelope_without_an_icon_opens_as_the_book_and_an_unknown_icon_is_the_book() {
    let l = lock("right");
    // Written before books had icons.
    let old = sealed_as(&l, "teal", None);
    let fields: serde_json::Value = serde_json::from_slice(&old).unwrap_or_else(|e| panic!("{e}"));
    assert!(fields.get("icon").is_none());
    // Its header, spelled out here rather than taken from `associated`: this is what every
    // envelope written before icons was sealed under, and it must never change.
    let salt = l.salt_id();
    assert_eq!(associated(Cost::TEST, &salt, "teal", None), format!("money-encrypted:1|argon2id|19|64|1|1|{salt}|aes-256-gcm|teal"));
    let e = Envelope::parse(&old).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!((e.icon, e.color), (BookIcon::Book, BookColor::Teal));
    assert_eq!(e.open("right").map(|(p, _)| p).ok().as_deref(), Some(BOOK));
    assert_eq!(e.open_with(&l).ok().as_deref(), Some(BOOK));
    // Written by a later Money with an icon this one doesn't have: it opens, with the book.
    let later = sealed_as(&l, "teal", Some("rocket"));
    let e = Envelope::parse(&later).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!((e.icon, e.color), (BookIcon::Book, BookColor::Teal));
    assert_eq!(e.open("right").map(|(p, _)| p).ok().as_deref(), Some(BOOK));
}

#[test]
fn a_receipts_file_opens_only_whole_with_its_own_key_and_under_its_own_name() {
    let (key, digits) = (file_key().unwrap(), file_digits().unwrap());
    assert_eq!(digits.len(), FILE_DIGITS);
    for plain in [&b""[..], b"%PDF-1.7 a receipt"] {
        let sealed = seal_file(plain, &key, &digits).unwrap();
        assert!(sealed.starts_with(b"money-receipt:1\n"));
        assert_eq!(sealed.len() as u64, plain.len() as u64 + crate::model::attachments::SEALED_EXTRA);
        assert_eq!(open_file(&sealed, &key, &digits).as_deref(), Some(plain));
        assert_eq!(open_file(&sealed, &file_key().unwrap(), &digits), None, "another key");
        assert_eq!(open_file(&sealed, &key, &file_digits().unwrap()), None, "another file's place");
        for at in 0..sealed.len() {
            let mut bad = sealed.clone();
            bad[at] ^= 1;
            assert_eq!(open_file(&bad, &key, &digits), None, "byte {at}");
            assert_eq!(open_file(&sealed[..at], &key, &digits), None, "cut at {at}");
        }
    }
    let a = seal_file(b"same", &key, &digits).unwrap();
    assert_ne!(a, seal_file(b"same", &key, &digits).unwrap(), "a new nonce every time");
    assert_eq!(open_file(&a, &FileKey("not base64".into()), &digits), None);
}
