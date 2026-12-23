//! Streaming HTML scanner backed by html5ever's spec-compliant tokenizer.
//!
//! No DOM tree is constructed: html5ever's [`Tokenizer`] emits tokens into a
//! small queue, and this module consumes them pull-style while maintaining an
//! open-element stack (`in_tag`, `in_id`, `parent_is`, ...). Input bytes are
//! decoded and fed in bounded UTF-8 chunks, so parsing is incremental and a
//! parser can stop as soon as it has matched what it needs.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::states::RawKind;
use html5ever::tokenizer::{
    BufferQueue, CharacterTokens, NullCharacterToken, TagKind, TagToken, Token as HtmlToken,
    TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};

use crate::errors::Error;

const VOID_ELEMENTS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

/// Number of input bytes decoded and fed to the tokenizer per step. Keeping
/// this small bounds the work done ahead of an early parser exit.
const CHUNK_SIZE: usize = 4096;

/// The kind of token emitted by [`Scanner::next`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenType {
    StartTag,
    EndTag,
    SelfClosingTag,
    Text,
}

/// One token emitted by [`Scanner::next`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub token_type: TokenType,
    /// Lower-case tag name for start/end tags.
    pub tag: String,
    /// Entity-decoded text for text tokens.
    pub text: String,
    /// Retained (and entity-decoded) attributes for start tags.
    pub attrs: Vec<(String, String)>,
    pub self_closing: bool,
}

impl Default for Token {
    fn default() -> Self {
        Self {
            token_type: TokenType::Text,
            tag: String::new(),
            text: String::new(),
            attrs: Vec::new(),
            self_closing: false,
        }
    }
}

impl Token {
    /// Returns the value of `key` and whether it was present.
    pub fn attr(&self, key: &str) -> Option<String> {
        self.attrs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.clone())
    }

    /// Returns the value of `key`, or `default` when absent.
    pub fn attr_or(&self, key: &str, default: &str) -> String {
        self.attr(key).unwrap_or_else(|| default.to_string())
    }

    /// Reports whether `key` is present.
    pub fn has_attr(&self, key: &str) -> bool {
        self.attrs.iter().any(|(k, _)| k.eq_ignore_ascii_case(key))
    }

    /// Returns the element's `id` attribute.
    pub fn id(&self) -> String {
        self.attr("id").unwrap_or_default()
    }

    /// Returns the element's `class` attribute.
    pub fn class(&self) -> String {
        self.attr("class").unwrap_or_default()
    }

    /// Reports whether the `class` attribute contains `want` as a whole word.
    pub fn class_has(&self, want: &str) -> bool {
        has_class(&self.class(), want)
    }
}

/// Reports whether the space-separated class list contains `want`.
pub fn has_class(class: &str, want: &str) -> bool {
    if want.is_empty() {
        return false;
    }
    class
        .split([' ', '\t', '\n', '\r', '\u{000c}'])
        .any(|word| word == want)
}

struct ScannedToken {
    token: Token,
    id: String,
    class: String,
}

/// Token sink that converts html5ever tokens into the scanner's token type
/// and pushes them onto a bounded queue.
struct QueueSink {
    queue: Rc<RefCell<VecDeque<ScannedToken>>>,
    filter: Option<Vec<String>>,
}

impl QueueSink {
    fn push(&self, token: Token, id: String, class: String) {
        self.queue
            .borrow_mut()
            .push_back(ScannedToken { token, id, class });
    }
}

impl TokenSink for QueueSink {
    type Handle = ();

    fn process_token(&self, token: HtmlToken, _line_number: u64) -> TokenSinkResult<()> {
        match token {
            TagToken(tag) => {
                let is_end = tag.kind == TagKind::EndTag;
                let name = tag.name.to_string().to_ascii_lowercase();
                let mut attrs: Vec<(String, String)> = Vec::new();
                let mut id = String::new();
                let mut class = String::new();

                if !is_end {
                    let mut id_seen = false;
                    let mut class_seen = false;
                    for attr in &tag.attrs {
                        let key = attr.name.local.to_string();
                        let value = attr.value.to_string();
                        if !id_seen && key.eq_ignore_ascii_case("id") {
                            id = value.clone();
                            id_seen = true;
                        }
                        if !class_seen && key.eq_ignore_ascii_case("class") {
                            class = value.clone();
                            class_seen = true;
                        }
                        let wanted = match &self.filter {
                            None => true,
                            Some(filter) => filter.iter().any(|w| w.eq_ignore_ascii_case(&key)),
                        };
                        if wanted {
                            attrs.push((key, value));
                        }
                    }
                }

                let token_type = if is_end {
                    TokenType::EndTag
                } else if tag.self_closing {
                    TokenType::SelfClosingTag
                } else {
                    TokenType::StartTag
                };
                let self_closing = tag.self_closing;
                let raw_kind = if !is_end {
                    match name.as_str() {
                        "script" => Some(RawKind::ScriptData),
                        "style" | "xmp" | "iframe" | "noembed" | "noframes" => {
                            Some(RawKind::Rawtext)
                        }
                        "title" | "textarea" => Some(RawKind::Rcdata),
                        _ => None,
                    }
                } else {
                    None
                };
                let plaintext = !is_end && name == "plaintext";

                self.push(
                    Token {
                        token_type,
                        tag: name,
                        text: String::new(),
                        attrs,
                        self_closing,
                    },
                    id,
                    class,
                );

                if plaintext {
                    TokenSinkResult::Plaintext
                } else if let Some(kind) = raw_kind {
                    TokenSinkResult::RawData(kind)
                } else {
                    TokenSinkResult::Continue
                }
            }
            CharacterTokens(text) => {
                self.push(
                    Token {
                        token_type: TokenType::Text,
                        text: text.to_string(),
                        ..Token::default()
                    },
                    String::new(),
                    String::new(),
                );
                TokenSinkResult::Continue
            }
            NullCharacterToken => {
                self.push(
                    Token {
                        token_type: TokenType::Text,
                        text: "\u{FFFD}".to_string(),
                        ..Token::default()
                    },
                    String::new(),
                    String::new(),
                );
                TokenSinkResult::Continue
            }
            _ => TokenSinkResult::Continue,
        }
    }
}

#[derive(Debug, Clone)]
struct Frame {
    tag: String,
    id: String,
    class: String,
}

/// Streaming HTML scanner with an open-element stack.
pub struct Scanner<'a> {
    data: &'a [u8],
    pos: usize,
    tokenizer: Option<Tokenizer<QueueSink>>,
    queue: Rc<RefCell<VecDeque<ScannedToken>>>,
    stack: Vec<Frame>,
    token: Token,
}

impl<'a> Scanner<'a> {
    /// Creates a scanner that returns all attributes.
    pub fn new(data: &'a [u8]) -> Self {
        Self::with_filter(data, None)
    }

    /// Creates a scanner returning only the named attributes
    /// (case-insensitive). Attribute filtering never affects the scanner's
    /// open-element stack.
    pub fn new_filtered(data: &'a [u8], attrs: &[&str]) -> Self {
        let filter = attrs.iter().map(|a| a.to_ascii_lowercase()).collect();
        Self::with_filter(data, Some(filter))
    }

    fn with_filter(data: &'a [u8], filter: Option<Vec<String>>) -> Self {
        let queue: Rc<RefCell<VecDeque<ScannedToken>>> = Rc::new(RefCell::new(VecDeque::new()));
        let sink = QueueSink {
            queue: Rc::clone(&queue),
            filter,
        };
        let tokenizer = Tokenizer::new(sink, TokenizerOpts::default());
        Self {
            data,
            pos: 0,
            tokenizer: Some(tokenizer),
            queue,
            stack: Vec::new(),
            token: Token::default(),
        }
    }

    /// Returns a tokenizer error that ended iteration, if any.
    ///
    /// html5ever recovers from malformed markup, so scanning never fails.
    pub fn err(&self) -> Option<Error> {
        None
    }

    /// Returns the token most recently returned by [`Scanner::next`].
    pub fn token(&self) -> &Token {
        &self.token
    }

    /// Returns the current open-element depth.
    pub fn depth(&self) -> usize {
        self.stack.len()
    }

    /// Reports whether an element with the given tag is open.
    pub fn in_tag(&self, tag: &str) -> bool {
        self.stack.iter().any(|f| f.tag == tag)
    }

    /// Reports whether an element with the given id is open.
    pub fn in_id(&self, id: &str) -> bool {
        self.stack.iter().any(|f| f.id == id)
    }

    /// Reports whether an open element has the given class.
    pub fn in_class(&self, class: &str) -> bool {
        self.stack.iter().any(|f| has_class(&f.class, class))
    }

    /// Reports whether the direct parent of the current element has `tag`.
    pub fn parent_is(&self, tag: &str) -> bool {
        if self.stack.len() < 2 {
            return false;
        }
        self.stack[self.stack.len() - 2].tag == tag
    }

    /// Reports whether the direct parent of the current element has `id`.
    pub fn parent_id_is(&self, id: &str) -> bool {
        if self.stack.len() < 2 {
            return false;
        }
        self.stack[self.stack.len() - 2].id == id
    }

    /// Reports whether the direct parent of the current element has `class`.
    pub fn parent_class_has(&self, class: &str) -> bool {
        if self.stack.len() < 2 {
            return false;
        }
        has_class(&self.stack[self.stack.len() - 2].class, class)
    }

    /// Reports whether the innermost open element has `tag`.
    pub fn current_is(&self, tag: &str) -> bool {
        self.stack.last().is_some_and(|f| f.tag == tag)
    }

    /// Returns the innermost open element's id.
    pub fn current_id(&self) -> String {
        self.stack.last().map(|f| f.id.clone()).unwrap_or_default()
    }

    /// Advances to the next start, end, self-closing or text token. Comments,
    /// doctypes and parse diagnostics are skipped.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> bool {
        loop {
            let queued = self.queue.borrow_mut().pop_front();
            if let Some(item) = queued {
                match item.token.token_type {
                    TokenType::StartTag | TokenType::SelfClosingTag => {
                        if !VOID_ELEMENTS.contains(&item.token.tag.as_str()) {
                            self.stack.push(Frame {
                                tag: item.token.tag.clone(),
                                id: item.id,
                                class: item.class,
                            });
                        }
                    }
                    TokenType::EndTag => {
                        if let Some(idx) = self.stack.iter().rposition(|f| f.tag == item.token.tag)
                        {
                            self.stack.truncate(idx);
                        }
                    }
                    TokenType::Text => {}
                }
                self.token = item.token;
                return true;
            }

            if self.tokenizer.is_none() {
                return false;
            }

            if let Some(chunk) = next_utf8_chunk(self.data, &mut self.pos, CHUNK_SIZE) {
                if let Some(tokenizer) = &self.tokenizer {
                    let input = BufferQueue::default();
                    input.push_back(StrTendril::from_slice(chunk.as_str()));
                    let _ = tokenizer.feed(&input);
                }
                continue;
            }

            // End of input: flush the tokenizer once, then drain its queue.
            if let Some(tokenizer) = self.tokenizer.take() {
                tokenizer.end();
            }
        }
    }
}

/// Decodes the next bounded UTF-8 chunk from `data`, never splitting a
/// multi-byte character across chunks. Invalid UTF-8 sequences are replaced
/// with U+FFFD.
fn next_utf8_chunk(data: &[u8], pos: &mut usize, max_len: usize) -> Option<String> {
    if *pos >= data.len() {
        return None;
    }
    let start = *pos;
    let mut end = (start + max_len).min(data.len());
    if end < data.len() {
        let mut back = 0;
        while end > start && back < 4 && (data[end] & 0xC0) == 0x80 {
            end -= 1;
            back += 1;
        }
        if end == start {
            end = (start + max_len).min(data.len());
        }
    }
    *pos = end;
    Some(String::from_utf8_lossy(&data[start..end]).into_owned())
}
