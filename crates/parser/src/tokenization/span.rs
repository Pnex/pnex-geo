//! Port of `tokenization/Span.js` and `tokenization/Graph.js`.
//! The graph edges are fields of the span: the spans live in the arena of the `Tokenizer`.

const MAX_SPAN_LENGTH: usize = 140;

pub type SpanId = usize;
pub type ClsId = usize;

#[derive(Debug, Clone, Default)]
pub struct Span {
    pub body: String,
    /// `body.toLowerCase()`
    pub norm: String,
    /// Positions in UTF-16 code units, as JS string indexes.
    pub start: usize,
    pub end: usize,
    /// `contains.numerals`
    pub numerals: bool,
    /// `contains.final.period`
    pub final_period: bool,
    /// Ids of the classifications in the `Tokenizer` arena, in insertion order (one per class).
    pub cls: Vec<ClsId>,
    pub child: Vec<SpanId>,
    pub next: Vec<SpanId>,
    pub prev: Vec<SpanId>,
    pub phrase: Vec<SpanId>,
    pub child_first: Option<SpanId>,
    pub child_last: Option<SpanId>,
}

impl Span {
    pub fn new(body: &str, start: usize) -> Span {
        let body = truncate(body).to_string();
        let end = start + u16_len(&body);
        Span {
            norm: body.to_lowercase(),
            numerals: body.bytes().any(|b| b.is_ascii_digit()),
            final_period: body.ends_with('.'),
            body,
            start,
            end,
            ..Default::default()
        }
    }

    /// Returns true if the span ranges overlap.
    pub fn intersects(&self, span: &Span) -> bool {
        self.start < span.end && self.end > span.start
    }

    /// Returns true if `self` totally covers the target span.
    pub fn covers(&self, span: &Span) -> bool {
        self.start <= span.start && self.end >= span.end
    }

    /// The distance between two spans in UTF-16 code units, negative as in JS when they touch backwards.
    pub fn distance(&self, span: &Span) -> i64 {
        if self.intersects(span) {
            return 0;
        }
        if self.end < span.start {
            return span.start as i64 - self.end as i64;
        }
        self.start as i64 - span.end as i64
    }
}

/// `Graph.add`: add an edge only one time.
pub fn add_edge(edges: &mut Vec<SpanId>, id: SpanId) {
    if !edges.contains(&id) {
        edges.push(id);
    }
}

pub fn u16_len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

/// `body.slice(0, MAX_SPAN_LENGTH)` in UTF-16 code units.
// shortcut: a surrogate pair cut at unit 140 is dropped (JS keeps the lone high surrogate), upgrade if the API stops cutting the text at 140 chars.
pub fn truncate(s: &str) -> &str {
    let mut units = 0;
    for (i, c) in s.char_indices() {
        units += c.len_utf16();
        if units > MAX_SPAN_LENGTH {
            return &s[..i];
        }
    }
    s
}

/// `s.slice(0, -1)` in UTF-16 code units. `None` if it would cut a surrogate pair.
pub fn drop_last_unit(s: &str) -> Option<&str> {
    let c = s.chars().next_back()?;
    (c.len_utf16() == 1).then(|| &s[..s.len() - c.len_utf8()])
}
