//! `normalize.c` for the address parser: `normalize_string_latin` with `COMPOSE | LOWERCASE |
//! SIMPLE_LATIN_ASCII`. utf8proc 1.3 gives the Unicode data in C.
//! shortcut: the Unicode data here is the data of the Rust standard library and of `unicode-normalization`
//! (a newer Unicode version): code points added after Unicode 9 can differ. Upgrade with a table from utf8proc.

use std::collections::HashMap;
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

#[path = "translit_rules.rs"]
mod rules;

/// `transliterate("html-escape", ..)`: the named entities, and `&#N;` for N in 0..=65535.
fn html_escape(s: &str) -> String {
    static NAMED: OnceLock<HashMap<&str, &str>> = OnceLock::new();
    let named = NAMED.get_or_init(|| rules::HTML_ESCAPE.iter().copied().collect());
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.find(';').filter(|&e| e <= 32);
        let key = end.map(|e| &rest[..=e]);
        let numeric = key.and_then(|k| {
            let d = k.strip_prefix("&#")?.strip_suffix(';')?;
            let ok = !d.is_empty()
                && d.len() <= 5
                && d.bytes().all(|b| b.is_ascii_digit())
                && (d == "0" || !d.starts_with('0'));
            ok.then(|| d.parse::<u32>().ok())
                .flatten()
                .filter(|&n| n <= 0xFFFF)
        });
        match (key, numeric) {
            // A NUL byte ends a C string.
            (Some(_), Some(0)) => return out,
            // shortcut: C writes the bytes of a surrogate (invalid UTF-8); here the reference stays.
            (Some(k), Some(n)) if char::from_u32(n).is_some() => {
                out.push(char::from_u32(n).unwrap());
                rest = &rest[k.len()..];
            }
            (Some(k), None) if named.contains_key(k) => {
                out.push_str(named[k]);
                rest = &rest[k.len()..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// `transliterate("latin-ascii-simple", ..)`: `html-escape`, then one punctuation character for another.
pub fn latin_ascii_simple(s: &str) -> String {
    static MAP: OnceLock<HashMap<char, &str>> = OnceLock::new();
    let map = MAP.get_or_init(|| {
        rules::LATIN_ASCII_SIMPLE
            .iter()
            .map(|(k, v)| (k.chars().next().unwrap(), *v))
            .collect()
    });
    let mut out = String::with_capacity(s.len());
    for c in html_escape(s).chars() {
        match map.get(&c) {
            Some(v) => out.push_str(v),
            None => out.push(c),
        }
    }
    out
}

/// `utf8proc_tolower`: the simple lowercase mapping (one code point).
pub fn lower_char(c: char) -> char {
    let mut l = c.to_lowercase();
    match (l.next(), l.next()) {
        (Some(x), None) => x,
        // U+0130 has a full mapping of two code points; its simple mapping is U+0069.
        _ if c == '\u{130}' => 'i',
        _ => c,
    }
}

/// `utf8_lower`: decompose, lowercase each code point, compose.
pub fn utf8_lower(s: &str) -> String {
    s.nfd().map(lower_char).nfc().collect()
}

/// The `ignorable` property of utf8proc: `Default_Ignorable_Code_Point` of Unicode 9.
fn ignorable(c: char) -> bool {
    matches!(c as u32,
        0xAD | 0x34F | 0x61C | 0x115F..=0x1160 | 0x17B4..=0x17B5 | 0x180B..=0x180E | 0x200B..=0x200F
        | 0x202A..=0x202E | 0x2060..=0x206F | 0x3164 | 0xFE00..=0xFE0F | 0xFEFF | 0xFFA0 | 0xFFF0..=0xFFF8
        | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A | 0xE0000..=0xE0FFF)
}

/// `utf8proc_map` with `NULLTERM | STABLE | IGNORE | NLF2LF | STRIPCC | COMPOSE`.
fn utf8proc_nfc(s: &str) -> String {
    let d: Vec<char> = s.chars().filter(|&c| !ignorable(c)).nfd().collect();
    let mut out = Vec::with_capacity(d.len());
    let mut i = 0;
    while i < d.len() {
        let c = d[i];
        if c == '\r' && d.get(i + 1) == Some(&'\n') {
            i += 1;
        }
        match c {
            '\n' | '\r' | '\u{85}' | '\u{b}' | '\u{c}' => out.push('\n'),
            '\t' => out.push(' '),
            c if (c as u32) < 0x20 || (0x7F..0xA0).contains(&(c as u32)) => {}
            c => out.push(c),
        }
        i += 1;
    }
    out.into_iter().nfc().collect()
}

/// `address_parser_normalize_string`.
pub fn normalize_string(s: &str) -> String {
    let s = s.split('\0').next().unwrap_or("");
    utf8proc_nfc(&utf8_lower(&latin_ascii_simple(s)))
}

#[cfg(all(test, not(postal_absent)))]
mod tests {
    use std::ffi::{CStr, CString, c_char, c_void};

    unsafe extern "C" {
        fn normalize_string_latin(s: *mut c_char, len: usize, options: u64) -> *mut c_char;
        fn transliterate(name: *mut c_char, s: *mut c_char, len: usize) -> *mut c_char;
        fn libpostal_setup_datadir(dir: *mut c_char) -> bool;
        fn free(p: *mut c_void);
    }
    // LIBPOSTAL_NORMALIZE_STRING_COMPOSE | LOWERCASE | SIMPLE_LATIN_ASCII
    const OPTIONS: u64 = (1 << 7) | (1 << 4) | (1 << 8);

    fn setup() -> bool {
        let Ok(dir) = std::env::var("LIBPOSTAL_DATA") else {
            return false;
        };
        let d = CString::new(dir).unwrap();
        unsafe { libpostal_setup_datadir(d.as_ptr() as *mut _) }
    }

    fn take(p: *mut c_char) -> Option<String> {
        if p.is_null() {
            return None;
        }
        // SAFETY: C returns a malloc'd NUL-terminated string.
        let s = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
        unsafe { free(p as *mut c_void) };
        Some(s)
    }

    pub fn c_normalize(s: &str) -> Option<String> {
        let c = CString::new(s).unwrap();
        take(unsafe { normalize_string_latin(c.as_ptr() as *mut _, s.len(), OPTIONS) })
    }

    fn cases() -> Vec<String> {
        let mut v: Vec<String> = [
            "Rue de l&apos;Église &amp; Fils &#233;t&#xe9; &#0233; &#65; &&amp; &amp &copy;&reg;",
            "ÉCOLE Straße İstanbul ǅemal ΣΊΣΥΦΟΣ “quotes” ‘single’ – — … «guillemets» ½",
            "line\r\nbreak\rcr\ttab\u{b}vt\u{c}ff\u{85}nel\u{1}ctl\u{9f}c1 soft\u{ad}hyphen zw\u{200b}sp",
            "e\u{301} a\u{308}\u{323} 한국어 ﬁ ＡＢＣ １２３",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        v.extend(crate::port::scanner::tests::texts());
        v
    }

    #[test]
    fn transliteration_as_c() {
        if !setup() {
            return;
        }
        let name = CString::new("latin-ascii-simple").unwrap();
        let mut bad = 0;
        for t in cases() {
            let t = t.replace('\0', " ");
            let c = CString::new(t.clone()).unwrap();
            let want = take(unsafe {
                transliterate(name.as_ptr() as *mut _, c.as_ptr() as *mut _, t.len())
            });
            if want.as_deref() != Some(super::latin_ascii_simple(&t).as_str()) {
                bad += 1;
                if bad <= 10 {
                    eprintln!(
                        "{t:?}\n  c:    {want:?}\n  port: {:?}",
                        super::latin_ascii_simple(&t)
                    );
                }
            }
        }
        assert_eq!(bad, 0);
    }

    #[test]
    fn normalize_as_c() {
        if !setup() {
            return;
        }
        let (mut bad, mut n) = (0, 0);
        for t in cases() {
            let t = t.replace('\0', " ");
            let want = c_normalize(&t).unwrap_or_else(|| t.clone());
            n += 1;
            if want != super::normalize_string(&t) {
                bad += 1;
                if bad <= 10 {
                    eprintln!(
                        "{t:?}\n  c:    {want:?}\n  port: {:?}",
                        super::normalize_string(&t)
                    );
                }
            }
        }
        eprintln!("{n} texts");
        assert_eq!(bad, 0);
    }
}
