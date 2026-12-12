//! `trie_search.c`: the phrases of a trie in a sequence of tokens. The code follows the C line by line, with
//! the same state machine, so that the phrases are the same.

use super::token::{self, Token};
use super::trie::{Node, Trie};

/// `phrase_t`: `len` tokens from `start`, and the data of the trie key.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Phrase {
    pub start: u32,
    pub len: u32,
    pub data: u32,
}

/// `strncmp(a, b, n) == 0` on NUL-terminated byte strings.
fn strneq(a: &[u8], b: &[u8], n: usize) -> bool {
    for k in 0..n {
        let (x, y) = (
            a.get(k).copied().unwrap_or(0),
            b.get(k).copied().unwrap_or(0),
        );
        if x != y {
            return false;
        }
        if x == 0 {
            return true;
        }
    }
    true
}

/// The byte at `i` of the text, 0 out of it (as the NUL at the end of a C string).
fn at(s: &[u8], i: isize) -> &[u8] {
    if i < 0 || i as usize >= s.len() {
        &[]
    } else {
        &s[i as usize..]
    }
}

/// `trie_node_search_tail_tokens`.
fn search_tail_tokens(
    t: &Trie,
    node: Node,
    s: &[u8],
    tokens: &[Token],
    tail_index: usize,
    token_index: usize,
) -> isize {
    let (tail, _) = t.data_node(node);
    let all = t.tail();
    let mut tp = tail as usize + tail_index;
    let c = |p: usize| all.get(p).copied().unwrap_or(0);
    if c(tp) == 0 {
        return token_index as isize - 1;
    }
    for i in token_index..tokens.len() {
        let tok = tokens[i];
        if c(tp) == 0 {
            return i as isize - 1;
        }
        if tok.kind == token::WHITESPACE && c(tp) == b' ' {
            continue;
        }
        if c(tp) == b' ' {
            tp += 1;
        }
        if strneq(&all[tp.min(all.len())..], &s[tok.offset..], tok.len) {
            tp += tok.len;
            if i == tokens.len() - 1 && c(tp) == 0 {
                return i as isize;
            }
        } else {
            return -1;
        }
    }
    -1
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Begin,
    Partial,
    Match,
    NoMatch,
}

/// `trie_search_tokens_with_phrases`: `s` is the text of the token offsets (the NUL-separated strings of a
/// `cstring_array` in the address parser).
pub fn search_tokens(t: &Trie, s: &[u8], tokens: &[Token]) -> Vec<Phrase> {
    let mut phrases = Vec::new();
    if tokens.is_empty() {
        return phrases;
    }
    let start = t.root();
    let (mut node_id, mut last_node_id) = (start, start);
    let mut node = t.node(node_id);
    let mut last_node = node;
    let mut data = 0u32;
    let (mut phrase_start, mut last_match_index): (isize, isize) = (0, -1);
    let (mut state, mut last_state) = (State::Begin, State::Begin);
    let n = tokens.len() as isize;
    let mut i: isize = 0;
    // `for (...; i < n; i++, last_state = state)`; a `continue` goes to the step.
    'tokens: while i < n {
        'body: {
            let tok = tokens[i as usize];
            let mut check_continuation = true;
            if tok.kind != token::WHITESPACE {
                let mut ptr = tok.offset as isize;
                let mut j = 0usize;
                while j < tok.len {
                    let mut offset = j + 1;
                    if j > 0 || last_node.base >= 0 {
                        node_id = t.transition(node, s[ptr as usize]);
                        node = t.node(node_id);
                    } else {
                        // The tail is on the node of the space: go back one character.
                        ptr -= 1;
                        offset = j;
                    }
                    if node.check != last_node_id as i32 && last_node.base >= 0 {
                        node_id = start;
                        last_node_id = start;
                        node = t.node(node_id);
                        last_node = node;
                        break;
                    } else if node.base < 0 {
                        let (tail, d) = t.data_node(node);
                        let ptr_len = tok.len - offset;
                        if matches!(last_state, State::NoMatch | State::Begin) {
                            phrase_start = i;
                        }
                        if strneq(
                            &t.tail()[(tail as usize).min(t.tail().len())..],
                            at(s, ptr + 1),
                            ptr_len,
                        ) {
                            let r = search_tail_tokens(t, node, s, tokens, ptr_len, i as usize + 1);
                            node_id = start;
                            node = t.node(node_id);
                            check_continuation = false;
                            if r != -1 {
                                last_match_index = r;
                                i = r;
                                last_state = State::Match;
                                data = d;
                            }
                        } else {
                            node_id = start;
                            node = t.node(node_id);
                        }
                        break;
                    }
                    j += 1;
                    ptr += 1;
                    last_node = node;
                    last_node_id = node_id;
                }
            } else {
                check_continuation = false;
                if matches!(state, State::Begin | State::NoMatch) {
                    break 'body;
                }
            }

            if node.check <= 0 || node_id == start {
                state = State::NoMatch;
                if last_match_index != -1 {
                    phrases.push(Phrase {
                        start: phrase_start as u32,
                        len: (last_match_index - phrase_start + 1) as u32,
                        data,
                    });
                    i = last_match_index;
                    last_match_index = -1;
                    phrase_start = 0;
                    node_id = start;
                    last_node_id = start;
                    node = t.node(start);
                    last_node = node;
                    break 'body;
                } else if last_state == State::Partial {
                    i = phrase_start;
                    last_match_index = -1;
                    phrase_start = 0;
                    node_id = start;
                    last_node_id = start;
                    node = t.node(start);
                    last_node = node;
                    break 'body;
                } else {
                    phrase_start = 0;
                }
                node_id = start;
                last_node_id = start;
                node = t.node(start);
                last_node = node;
            } else {
                state = State::Partial;
                if node.base >= 0 && matches!(last_state, State::NoMatch | State::Begin) {
                    phrase_start = i;
                }
                let terminal = t.transition_node(node, 0);
                if terminal.check == node_id as i32 {
                    state = State::Match;
                    data = t.data_node(terminal).1;
                    last_match_index = i;
                }
                if i == n - 1 {
                    if last_match_index == -1 {
                        break 'tokens;
                    }
                    phrases.push(Phrase {
                        start: phrase_start as u32,
                        len: (last_match_index - phrase_start + 1) as u32,
                        data,
                    });
                    i = last_match_index;
                    last_match_index = -1;
                    phrase_start = 0;
                    node_id = start;
                    last_node_id = start;
                    node = t.node(start);
                    last_node = node;
                    state = State::NoMatch;
                    break 'body;
                }
                if check_continuation {
                    let cont_id = t.transition(node, b' ');
                    let cont = t.node(cont_id);
                    if tok.kind == token::IDEOGRAPHIC_CHAR && cont.check != node_id as i32 {
                        last_node_id = node_id;
                        last_node = node;
                    } else if cont.check != node_id as i32 && last_match_index != -1 {
                        phrases.push(Phrase {
                            start: phrase_start as u32,
                            len: (last_match_index - phrase_start + 1) as u32,
                            data,
                        });
                        i = last_match_index;
                        last_match_index = -1;
                        phrase_start = 0;
                        node_id = start;
                        last_node_id = start;
                        node = t.node(start);
                        last_node = node;
                        state = State::Begin;
                    } else if cont.check != node_id as i32 {
                        state = State::NoMatch;
                        phrase_start = 0;
                        node_id = start;
                        last_node_id = start;
                        node = t.node(start);
                        last_node = node;
                    } else {
                        last_node = cont;
                        node = cont;
                        last_node_id = cont_id;
                        node_id = cont_id;
                    }
                }
            }
        }
        i += 1;
        last_state = state;
    }
    if last_match_index != -1 {
        phrases.push(Phrase {
            start: phrase_start as u32,
            len: (last_match_index - phrase_start + 1) as u32,
            data,
        });
    }
    phrases
}

/// `token_phrase_memberships`: for each token, the index of its phrase, or -1. As in C, the values are pushed
/// in order: phrases that overlap make the array longer.
pub fn memberships(phrases: &[Phrase], n: usize) -> Vec<i64> {
    let mut out = Vec::with_capacity(n);
    let mut i = 0i64;
    for (j, p) in phrases.iter().enumerate() {
        while i < p.start as i64 {
            out.push(-1);
            i += 1;
        }
        i = p.start as i64;
        while i < (p.start + p.len) as i64 {
            out.push(j as i64);
            i += 1;
        }
    }
    while i < n as i64 {
        out.push(-1);
        i += 1;
    }
    out
}

#[cfg(all(test, not(postal_absent)))]
mod tests {
    use super::{Phrase, Token};
    use crate::port::normalize::{normalize_string, normalize_token, token_options};
    use std::ffi::{CString, c_char, c_void};

    #[repr(C)]
    struct CToken {
        offset: usize,
        len: usize,
        kind: u16,
    }
    #[repr(C)]
    struct CArray<T> {
        n: usize,
        m: usize,
        a: *mut T,
    }
    unsafe extern "C" {
        fn trie_load(path: *mut c_char) -> *mut c_void;
        fn trie_search_tokens_with_phrases(
            t: *mut c_void,
            s: *mut c_char,
            tokens: *mut CArray<CToken>,
            out: *mut *mut CArray<Phrase>,
        ) -> bool;
        fn free(p: *mut c_void);
    }

    /// The text of the normalized tokens (NUL-separated) and their tokens, as `address_parser_context_fill`.
    pub fn admin_tokens(text: &str, options: u64) -> (Vec<u8>, Vec<Token>) {
        let norm = normalize_string(text);
        let mut buf = String::new();
        let mut toks = Vec::new();
        for t in crate::port::scanner::tokenize(&norm) {
            use crate::port::token::*;
            if matches!(
                t.kind,
                COMMA
                    | NEWLINE
                    | HYPHEN
                    | DASH
                    | BREAKING_DASH
                    | SEMICOLON
                    | PUNCT_OPEN
                    | PUNCT_CLOSE
                    | INVALID_CHAR
                    | PERIOD
                    | COLON
            ) {
                continue;
            }
            let off = buf.len();
            normalize_token(&mut buf, &norm, t, options);
            toks.push(Token {
                offset: off,
                len: buf.len() - off,
                kind: t.kind,
            });
            buf.push('\0');
        }
        (buf.into_bytes(), toks)
    }

    fn c_search(trie: *mut c_void, buf: &[u8], toks: &[Token]) -> Vec<Phrase> {
        let mut ct: Vec<CToken> = toks
            .iter()
            .map(|t| CToken {
                offset: t.offset,
                len: t.len,
                kind: t.kind,
            })
            .collect();
        let mut arr = CArray {
            n: ct.len(),
            m: ct.len(),
            a: ct.as_mut_ptr(),
        };
        let mut s = buf.to_vec();
        s.push(0);
        let mut out: *mut CArray<Phrase> = std::ptr::null_mut();
        // SAFETY: C reads the tokens and the text, and allocates the phrase array that the test frees.
        unsafe {
            trie_search_tokens_with_phrases(
                trie,
                s.as_mut_ptr() as *mut c_char,
                &mut arr,
                &mut out,
            );
            if out.is_null() {
                return Vec::new();
            }
            let v = (0..(*out).n).map(|i| *(*out).a.add(i)).collect();
            free((*out).a as *mut c_void);
            free(out as *mut c_void);
            v
        }
    }

    #[test]
    fn phrases_as_c() {
        let Ok(dir) = std::env::var("LIBPOSTAL_DATA") else {
            return;
        };
        let p = crate::port::Parser::load(std::path::Path::new(&dir)).unwrap();
        let load = |f: &str| {
            let c = CString::new(format!("{dir}/address_parser/{f}")).unwrap();
            unsafe { trie_load(c.as_ptr() as *mut c_char) }
        };
        let (c_phrases, c_postal) = (
            load("address_parser_phrases.dat"),
            load("address_parser_postal_codes.dat"),
        );
        let (mut bad, mut n, mut found) = (0, 0, 0);
        for text in crate::port::scanner::tests::texts() {
            let (buf, toks) = admin_tokens(&text.replace('\0', " "), token_options::ADMIN);
            for (ours, c) in [(&p.phrases, c_phrases), (&p.postal_codes, c_postal)] {
                let (a, b) = (
                    super::search_tokens(ours, &buf, &toks),
                    c_search(c, &buf, &toks),
                );
                n += 1;
                found += a.len();
                if a != b {
                    bad += 1;
                    if bad <= 10 {
                        eprintln!("{text:?}\n  c:    {b:?}\n  port: {a:?}");
                    }
                }
            }
        }
        eprintln!("{n} searches, {found} phrases");
        assert_eq!(bad, 0);
    }
}
