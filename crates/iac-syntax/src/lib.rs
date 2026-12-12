//! Strict, positioned YAML data parsing. No file loading or schema conversion.
use std::{collections::BTreeMap, rc::Rc};
pub mod cst;
mod fuel;
pub mod surface_scalar;
use fuel::{Budget, MeteredChars};
use yaml_rust2::scanner::{Marker, Scanner, TScalarStyle, Token, TokenType as T};

pub const MAX_BYTES: usize = 1_048_576;
pub const MAX_DOCUMENTS: usize = 256;
pub const MAX_DEPTH: usize = 24;
pub const MAX_NODES: usize = 100_000;
pub const MAX_SCALAR_BYTES: usize = 65_536;
pub const MAX_KEY_BYTES: usize = 256;
pub const MAX_ITEMS: usize = 8192;
const MAX_INTEGER: i64 = 9_007_199_254_740_991;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    pub line: usize,
    pub column: usize,
    pub offset: usize,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub message: String,
    pub position: Position,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Plain,
    SingleQuoted,
    DoubleQuoted,
    Literal,
    Folded,
    Block,
    Flow,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScalarKind {
    Null,
    Boolean(bool),
    Integer(i64),
    Float,
    String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scalar {
    pub text: String,
    pub kind: ScalarKind,
    /// Decoded content segments for literal/folded scalars. Each segment stays
    /// on one physical source line; synthetic and non-block scalars have none.
    pub source_segments: Vec<ScalarSourceSegment>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScalarSourceSegment {
    pub start: usize,
    pub end: usize,
    pub position: Position,
}
impl Scalar {
    pub fn source_position(&self, offset: usize) -> Option<Position> {
        let segment = self
            .source_segments
            .iter()
            .find(|segment| segment.start <= offset && offset < segment.end)?;
        let prefix = self.text.get(segment.start..offset)?;
        Some(Position {
            line: segment.position.line,
            column: segment.position.column + prefix.chars().count(),
            offset: segment.position.offset + prefix.len(),
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Scalar(Scalar),
    Sequence(Vec<Node>),
    Mapping(Vec<(Node, Node)>),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub position: Position,
    pub style: Style,
    pub value: Value,
}
/// Original UTF-8 source (including comments/blank lines) is retained losslessly.
/// Valid documents also expose an attached-trivia concrete syntax tree.
pub struct ParseResult {
    pub cst: Option<cst::Cst>,
    pub source: String,
    pub fuel_spent: usize,
    pub documents: Vec<Node>,
    pub diagnostics: Vec<Diagnostic>,
}
impl ParseResult {
    pub fn is_valid(&self) -> bool {
        self.diagnostics.is_empty()
    }
}

struct Reader<'a> {
    source: &'a str,
    scanner: Scanner<MeteredChars<'a>>,
    look: Option<Token>,
    lines: Vec<Vec<usize>>,
    diagnostics: Vec<Diagnostic>,
    nodes: usize,
    budget: Rc<Budget>,
}
type Result<T> = std::result::Result<T, Diagnostic>;
impl Reader<'_> {
    fn position(&self, mark: Marker) -> Position {
        let line = mark.line().max(1);
        let offsets = self
            .lines
            .get(line - 1)
            .unwrap_or_else(|| self.lines.last().unwrap());
        let column = mark.col(); // scanner columns are zero-based despite its rustdoc.
        let offset = offsets
            .get(column)
            .copied()
            .unwrap_or_else(|| *offsets.last().unwrap());
        Position {
            line,
            column: column + 1,
            offset,
        }
    }
    fn error(&self, code: &'static str, message: impl Into<String>, mark: Marker) -> Diagnostic {
        Diagnostic {
            code,
            message: message.into(),
            position: self.position(mark),
        }
    }
    fn limit(&self, name: &str, value: usize, limit: usize, mark: Marker) -> Diagnostic {
        self.error(
            "PLG-2006",
            format!("{name} {value} exceeds the limit {limit}"),
            mark,
        )
    }
    fn peek(&mut self) -> Result<Token> {
        if self.look.is_none() {
            let scanned = self.scanner.next_token();
            if self.budget.exhausted() {
                return Err(self.limit(
                    "parse_steps",
                    self.budget.limit().saturating_add(1),
                    self.budget.limit(),
                    self.scanner.mark(),
                ));
            }
            let token = scanned
                .map_err(|e| {
                    if e.info() == "recursion limit exceeded" {
                        self.limit("depth", MAX_DEPTH + 1, MAX_DEPTH, *e.marker())
                    } else {
                        self.error(
                            "PLG-2005",
                            format!("syntax error: {}", e.info()),
                            *e.marker(),
                        )
                    }
                })?
                .ok_or_else(|| {
                    self.error(
                        "PLG-2005",
                        "syntax error: unexpected end",
                        self.scanner.mark(),
                    )
                })?;
            self.look = Some(token);
        }
        Ok(self.look.as_ref().unwrap().clone())
    }
    fn take(&mut self) -> Result<Token> {
        let value = self.peek()?;
        self.look = None;
        Ok(value)
    }
    fn syntax(&self, mark: Marker, detail: &str) -> Diagnostic {
        self.error("PLG-2005", format!("syntax error: {detail}"), mark)
    }
    fn node(&mut self, mark: Marker, style: Style, value: Value) -> Result<Node> {
        self.nodes += 1;
        if self.nodes > MAX_NODES {
            return Err(self.limit("nodes", self.nodes, MAX_NODES, mark));
        }
        if !self.budget.charge(1) {
            return Err(self.limit(
                "parse_steps",
                self.budget.limit().saturating_add(1),
                self.budget.limit(),
                mark,
            ));
        }
        Ok(Node {
            position: self.position(mark),
            style,
            value,
        })
    }
    fn scalar(
        &mut self,
        text: String,
        style: TScalarStyle,
        mark: Marker,
        key: bool,
    ) -> Result<Node> {
        if text.len() > MAX_SCALAR_BYTES {
            return Err(self.limit("scalar_bytes", text.len(), MAX_SCALAR_BYTES, mark));
        }
        if text.contains('\0') {
            return Err(self.syntax(mark, "invalid escape: NUL"));
        }
        if let Some(c) = text.chars().find(|c| bidi(*c)) {
            return Err(self.syntax(
                mark,
                &format!("bidirectional control character U+{:04X}", c as u32),
            ));
        }
        let style = match style {
            TScalarStyle::Plain => Style::Plain,
            TScalarStyle::SingleQuoted => Style::SingleQuoted,
            TScalarStyle::DoubleQuoted => Style::DoubleQuoted,
            TScalarStyle::Literal => Style::Literal,
            TScalarStyle::Folded => Style::Folded,
        };
        let kind = if key || style != Style::Plain {
            ScalarKind::String
        } else {
            classify(&text)
                .map_err(|()| self.error("PLG-3107", "integer outside safe range", mark))?
        };
        let source_segments = if matches!(style, Style::Literal | Style::Folded) {
            self.block_scalar_segments(&text, mark)
        } else {
            Vec::new()
        };
        self.node(
            mark,
            style,
            Value::Scalar(Scalar {
                text,
                kind,
                source_segments,
            }),
        )
    }
    fn block_scalar_segments(&self, text: &str, mark: Marker) -> Vec<ScalarSourceSegment> {
        // YAML folding changes only separators between content lines. Their
        // decoded characters remain contiguous, allowing compact exact mapping
        // without duplicating the source or storing one entry per character.
        let raw_lines = &self.lines[mark.line().min(self.lines.len())..];
        let raw = |offsets: &Vec<usize>| {
            let start = offsets.first().copied().unwrap_or(self.source.len());
            let end = offsets.last().copied().unwrap_or(start);
            &self.source[start..end]
        };
        let Some(first) = raw_lines.iter().find(|line| !raw(line).trim().is_empty()) else {
            return Vec::new();
        };
        let Some(first_decoded) = text.split('\n').find(|line| !line.trim().is_empty()) else {
            return Vec::new();
        };
        let raw_indent = raw(first).bytes().take_while(|b| *b == b' ').count();
        let kept_indent = first_decoded.bytes().take_while(|b| *b == b' ').count();
        let Some(indent) = raw_indent.checked_sub(kept_indent) else {
            return Vec::new();
        };
        let mut cursor = 0;
        let mut result = Vec::new();
        for (index, offsets) in raw_lines.iter().enumerate() {
            let line = raw(offsets);
            if line.trim().is_empty() {
                continue;
            }
            if line.bytes().take_while(|b| *b == b' ').count() < indent {
                break;
            }
            let content = &line[indent..];
            let Some(relative) = text[cursor..].find(content) else {
                break;
            };
            if !text[cursor..cursor + relative]
                .chars()
                .all(char::is_whitespace)
            {
                break;
            }
            let start = cursor + relative;
            let end = start + content.len();
            result.push(ScalarSourceSegment {
                start,
                end,
                position: Position {
                    line: mark.line() + index + 1,
                    column: indent + 1,
                    offset: offsets[0] + indent,
                },
            });
            cursor = end;
            if cursor == text.len() {
                break;
            }
        }
        result
    }
    fn null(&mut self, mark: Marker) -> Result<Node> {
        self.scalar(String::new(), TScalarStyle::Plain, mark, false)
    }
    fn decorations(&mut self) -> Result<()> {
        loop {
            let token = self.peek()?;
            let (code, message) = match &token.1 {
                T::Anchor(name) => (
                    "PLG-2002",
                    format!("YAML alias \"{name}\" is not allowed; use use: to reuse content"),
                ),
                T::Tag(handle, suffix) => (
                    "PLG-2003",
                    format!("YAML tag \"{handle}{suffix}\" is not allowed"),
                ),
                _ => break,
            };
            self.take()?;
            self.diagnostics.push(self.error(code, message, token.0));
        }
        Ok(())
    }
    fn parse_node(&mut self, depth: usize, key: bool) -> Result<Node> {
        self.decorations()?;
        let token = self.peek()?;
        match token.1 {
            T::Scalar(style, text) => {
                self.take()?;
                self.scalar(text, style, token.0, key)
            }
            T::Alias(ref name) => {
                self.take()?;
                self.diagnostics.push(self.error(
                    "PLG-2002",
                    format!("YAML alias \"{name}\" is not allowed; use use: to reuse content"),
                    token.0,
                ));
                self.scalar(
                    if key { name.clone() } else { String::new() },
                    TScalarStyle::Plain,
                    token.0,
                    key,
                )
            }
            T::BlockMappingStart
            | T::FlowMappingStart
            | T::BlockSequenceStart
            | T::FlowSequenceStart
            | T::BlockEntry => {
                if key {
                    return Err(self.syntax(token.0, "complex mapping key"));
                }
                if depth >= MAX_DEPTH {
                    return Err(self.limit("depth", depth + 1, MAX_DEPTH, token.0));
                }
                match token.1 {
                    T::BlockMappingStart => self.mapping(depth + 1, false),
                    T::FlowMappingStart => self.mapping(depth + 1, true),
                    T::FlowSequenceStart => self.sequence(depth + 1, true, false),
                    T::BlockSequenceStart => self.sequence(depth + 1, false, false),
                    _ => self.sequence(depth + 1, false, true),
                }
            }
            _ if key => Err(self.syntax(token.0, "empty mapping key")),
            _ => self.null(token.0),
        }
    }
    fn key(&mut self, depth: usize, seen: &mut BTreeMap<String, Position>) -> Result<Node> {
        let token = self.peek()?;
        let key = self.parse_node(depth, true)?;
        let Value::Scalar(ref scalar) = key.value else {
            return Err(self.syntax(token.0, "complex mapping key"));
        };
        if scalar.text.is_empty() {
            return Err(self.syntax(token.0, "empty mapping key"));
        }
        if scalar.text.len() > MAX_KEY_BYTES {
            return Err(Diagnostic {
                code: "PLG-2006",
                message: format!(
                    "key_bytes {} exceeds the limit {MAX_KEY_BYTES}",
                    scalar.text.len()
                ),
                position: key.position,
            });
        }
        if scalar.text == "<<" {
            self.diagnostics.push(Diagnostic {
                code: "PLG-2004",
                message: "YAML merge key \"<<\" is not allowed".into(),
                position: key.position,
            });
        }
        if let Some(first) = seen.insert(scalar.text.clone(), key.position) {
            self.diagnostics.push(Diagnostic {
                code: "PLG-2001",
                message: format!(
                    "duplicate key \"{}\" (first defined at line {}) (first column {})",
                    scalar.text, first.line, first.column
                ),
                position: key.position,
            });
            seen.insert(scalar.text.clone(), first);
        }
        Ok(key)
    }
    fn mapping(&mut self, depth: usize, flow: bool) -> Result<Node> {
        let start = self.take()?.0;
        let mut entries = Vec::new();
        let mut seen = BTreeMap::new();
        loop {
            let token = self.peek()?;
            if matches!(
                (&token.1, flow),
                (T::FlowMappingEnd, true) | (T::BlockEnd, false)
            ) {
                self.take()?;
                break;
            }
            if entries.len() >= MAX_ITEMS {
                return Err(self.limit("collection_items", entries.len() + 1, MAX_ITEMS, token.0));
            }
            if matches!(token.1, T::Key) {
                self.take()?;
            } else if !flow {
                return Err(self.syntax(token.0, "expected mapping key"));
            }
            let key = self.key(depth, &mut seen)?;
            let next = self.peek()?;
            let value = if matches!(next.1, T::Value) {
                self.take()?;
                self.parse_node(depth, false)?
            } else {
                self.null(next.0)?
            };
            entries.push((key, value));
            if flow {
                let next = self.peek()?;
                if matches!(next.1, T::FlowEntry) {
                    self.take()?;
                } else if !matches!(next.1, T::FlowMappingEnd) {
                    return Err(self.syntax(next.0, "expected comma or mapping end"));
                }
            }
        }
        self.node(
            start,
            if flow { Style::Flow } else { Style::Block },
            Value::Mapping(entries),
        )
    }
    fn sequence(&mut self, depth: usize, flow: bool, indentless: bool) -> Result<Node> {
        let start = if indentless {
            self.peek()?.0
        } else {
            self.take()?.0
        };
        let mut entries = Vec::new();
        loop {
            let token = self.peek()?;
            if matches!(
                (&token.1, flow),
                (T::FlowSequenceEnd, true) | (T::BlockEnd, false)
            ) {
                if !indentless {
                    self.take()?;
                }
                break;
            }
            if indentless && !matches!(token.1, T::BlockEntry) {
                break;
            }
            if entries.len() >= MAX_ITEMS {
                return Err(self.limit("collection_items", entries.len() + 1, MAX_ITEMS, token.0));
            }
            if !flow {
                if !matches!(token.1, T::BlockEntry) {
                    return Err(self.syntax(token.0, "expected sequence entry"));
                }
                self.take()?;
            }
            let before = self.peek()?;
            let value = if flow && matches!(before.1, T::Key) {
                if depth >= MAX_DEPTH {
                    return Err(self.limit("depth", depth + 1, MAX_DEPTH, before.0));
                }
                self.take()?;
                let mut seen = BTreeMap::new();
                let key = self.key(depth + 1, &mut seen)?;
                let next = self.peek()?;
                let value = if matches!(next.1, T::Value) {
                    self.take()?;
                    self.parse_node(depth + 1, false)?
                } else {
                    self.null(next.0)?
                };
                self.node(before.0, Style::Flow, Value::Mapping(vec![(key, value)]))?
            } else {
                self.parse_node(depth, false)?
            };
            if self.peek()?.0 == before.0
                && !matches!(before.1, T::BlockEntry | T::BlockEnd | T::Key)
            {
                return Err(self.syntax(before.0, "expected sequence value"));
            }
            entries.push(value);
            if flow {
                let next = self.peek()?;
                if matches!(next.1, T::FlowEntry) {
                    self.take()?;
                } else if !matches!(next.1, T::FlowSequenceEnd) {
                    return Err(self.syntax(next.0, "expected comma or sequence end"));
                }
            }
        }
        self.node(
            start,
            if flow { Style::Flow } else { Style::Block },
            Value::Sequence(entries),
        )
    }
    fn stream(&mut self) -> Result<Vec<Node>> {
        self.take()?;
        let mut docs = Vec::new();
        let mut explicit = false;
        let mut version_seen = false;
        let mut implicit_allowed = true;
        loop {
            let token = self.peek()?;
            match token.1 {
                T::StreamEnd if explicit => {
                    return Err(self.syntax(token.0, "expected document start after directive"));
                }
                T::StreamEnd => break,
                T::VersionDirective(1, 2) => {
                    if version_seen {
                        return Err(self.syntax(token.0, "duplicate YAML directive"));
                    }
                    version_seen = true;
                    self.take()?;
                    explicit = true;
                    continue;
                }
                T::VersionDirective(major, minor) => {
                    return Err(self.syntax(
                        token.0,
                        &format!("unsupported YAML version {major}.{minor}"),
                    ));
                }
                T::TagDirective(ref handle, ref prefix) => {
                    self.diagnostics.push(self.error(
                        "PLG-2003",
                        format!("YAML tag \"%TAG {handle} {prefix}\" is not allowed"),
                        token.0,
                    ));
                    self.take()?;
                    explicit = true;
                    continue;
                }
                T::DocumentStart => {
                    self.take()?;
                    explicit = false;
                    version_seen = false;
                }
                _ if explicit => {
                    return Err(self.syntax(token.0, "expected document start after directive"));
                }
                _ if !implicit_allowed => {
                    return Err(self.syntax(token.0, "expected document start"));
                }
                _ => (),
            }
            implicit_allowed = false;
            if docs.len() >= MAX_DOCUMENTS {
                return Err(self.limit("documents", docs.len() + 1, MAX_DOCUMENTS, token.0));
            }
            docs.push(self.parse_node(0, false)?);
            let end = self.peek()?;
            match end.1 {
                T::DocumentEnd => {
                    self.take()?;
                }
                T::DocumentStart | T::StreamEnd => (),
                _ => return Err(self.syntax(end.0, "expected document boundary")),
            }
        }
        Ok(docs)
    }
}

fn bidi(c: char) -> bool {
    matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
}
fn classify(text: &str) -> std::result::Result<ScalarKind, ()> {
    if matches!(text, "" | "~" | "null" | "Null" | "NULL") {
        return Ok(ScalarKind::Null);
    }
    if matches!(text, "true" | "True" | "TRUE") {
        return Ok(ScalarKind::Boolean(true));
    }
    if matches!(text, "false" | "False" | "FALSE") {
        return Ok(ScalarKind::Boolean(false));
    }
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    let based = text
        .strip_prefix("0o")
        .map(|s| (s, 8))
        .or_else(|| text.strip_prefix("0x").map(|s| (s, 16)));
    if let Some((s, radix)) =
        based.filter(|(s, r)| !s.is_empty() && s.chars().all(|c| c.is_digit(*r)))
    {
        let n = i64::from_str_radix(s, radix).map_err(|_| ())?;
        return if n <= MAX_INTEGER {
            Ok(ScalarKind::Integer(n))
        } else {
            Err(())
        };
    }
    if !digits.is_empty() && digits.bytes().all(|c| c.is_ascii_digit()) {
        let n = text.parse::<i64>().map_err(|_| ())?;
        return if (-MAX_INTEGER..=MAX_INTEGER).contains(&n) {
            Ok(ScalarKind::Integer(n))
        } else {
            Err(())
        };
    }
    if matches!(digits, ".inf" | ".Inf" | ".INF") || matches!(text, ".nan" | ".NaN" | ".NAN") {
        return Ok(ScalarKind::Float);
    }
    let mut exponent = digits.split(['e', 'E']);
    let mantissa = exponent.next().unwrap_or("");
    let exp = exponent.next();
    let exp_valid = exp.is_none_or(|s| {
        let s = s.strip_prefix(['+', '-']).unwrap_or(s);
        !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
    });
    let mut dot = mantissa.split('.');
    let a = dot.next().unwrap_or("");
    let b = dot.next();
    if exponent.next().is_none()
        && exp_valid
        && dot.next().is_none()
        && (!a.is_empty() || b.is_some_and(|s| !s.is_empty()))
        && a.bytes().all(|c| c.is_ascii_digit())
        && b.is_none_or(|s| s.bytes().all(|c| c.is_ascii_digit()))
        && (b.is_some() || exp.is_some())
    {
        return Ok(ScalarKind::Float);
    }
    Ok(ScalarKind::String)
}

fn position_at(text: &str, offset: usize) -> Position {
    let mut line = 1;
    let mut column = 1;
    let mut cr = false;
    for c in text[..offset].chars() {
        if c == '\n' && cr {
            cr = false;
            continue;
        }
        if matches!(c, '\r' | '\n') {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
        cr = c == '\r';
    }
    Position {
        line,
        column,
        offset,
    }
}

pub fn parse(bytes: &[u8]) -> ParseResult {
    parse_with_fuel(bytes, 64 * bytes.len().min(MAX_BYTES) + 10000)
}

/// Lower the normal fuel budget for deterministic exhaustion tests. A caller
/// cannot raise the configured hard limit through this entry point.
pub fn parse_with_fuel(bytes: &[u8], fuel: usize) -> ParseResult {
    let origin = Position {
        line: 1,
        column: 1,
        offset: 0,
    };
    let failure = |code, message, position| ParseResult {
        cst: None,
        source: String::new(),
        fuel_spent: 0,
        documents: Vec::new(),
        diagnostics: vec![Diagnostic {
            code,
            message,
            position,
        }],
    };
    if bytes.len() > MAX_BYTES {
        return failure(
            "PLG-2006",
            format!("file_bytes {} exceeds the limit {MAX_BYTES}", bytes.len()),
            origin,
        );
    }
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    let (source, mut raw_failure) = match std::str::from_utf8(bytes) {
        Ok(s) => (s, None),
        Err(e) => {
            let prefix =
                std::str::from_utf8(&bytes[..e.valid_up_to()]).expect("validated UTF-8 prefix");
            (
                prefix,
                Some(Diagnostic {
                    code: "PLG-2007",
                    message: format!("invalid UTF-8 at byte {}", e.valid_up_to()),
                    position: position_at(prefix, prefix.len()),
                }),
            )
        }
    };
    for (offset, c) in source.char_indices() {
        if (c.is_control() && !matches!(c, '\t' | '\n' | '\r')) || bidi(c) {
            raw_failure = Some(Diagnostic {
                code: if bidi(c) { "PLG-2005" } else { "PLG-2007" },
                message: if bidi(c) {
                    format!(
                        "syntax error: bidirectional control character U+{:04X}",
                        c as u32
                    )
                } else {
                    format!("invalid UTF-8 at byte {offset}")
                },
                position: position_at(source, offset),
            });
            break;
        }
    }
    // Parse the valid prefix to retain earlier recoverable findings. The appended
    // newline only closes scanner lookahead; synthetic EOF errors are discarded.
    let prefix;
    let text = if let Some(error) = &raw_failure {
        prefix = format!("{}\n", &source[..error.position.offset]);
        prefix.as_str()
    } else {
        source
    };
    let mut lines = Vec::new();
    let mut start = 0;
    let mut previous_cr = false;
    for (offset, c) in text.char_indices() {
        if c == '\n' && previous_cr {
            start = offset + 1;
            previous_cr = false;
            continue;
        }
        if c == '\r' || c == '\n' {
            lines.push((start, &text[start..offset]));
            start = offset + c.len_utf8();
        }
        previous_cr = c == '\r';
    }
    lines.push((start, &text[start..]));
    let lines = lines
        .into_iter()
        .map(|(start, text)| {
            text.char_indices()
                .map(|(i, _)| start + i)
                .chain(std::iter::once(start + text.len()))
                .collect()
        })
        .collect();
    let budget = Budget::new(fuel.min(64 * bytes.len() + 10000));
    let mut reader = Reader {
        source: text,
        scanner: Scanner::new(MeteredChars::new(text, budget.clone())),
        look: None,
        lines,
        diagnostics: Vec::new(),
        nodes: 0,
        budget: budget.clone(),
    };
    let documents = match reader.stream() {
        Ok(d) => d,
        Err(error) => {
            reader.diagnostics.push(error);
            Vec::new()
        }
    };
    if let Some(error) = raw_failure {
        reader.diagnostics.retain(|d| {
            d.position.offset < error.position.offset && !d.message.contains("unexpected end")
        });
        if !reader
            .diagnostics
            .iter()
            .any(|d| matches!(d.code, "PLG-2005" | "PLG-2006" | "PLG-2007" | "PLG-3107"))
        {
            reader.diagnostics.push(error);
        }
    }
    let cst = if reader.diagnostics.is_empty() {
        if budget.charge(source.len().saturating_mul(8).saturating_add(reader.nodes)) {
            Some(cst::Cst::from_source(source, &documents))
        } else {
            reader.diagnostics.push(reader.limit(
                "parse_steps",
                budget.limit().saturating_add(1),
                budget.limit(),
                reader.scanner.mark(),
            ));
            None
        }
    } else {
        None
    };
    ParseResult {
        cst,
        source: source.into(),
        fuel_spent: budget.spent(),
        documents: if reader.diagnostics.is_empty() {
            documents
        } else {
            Vec::new()
        },
        diagnostics: reader.diagnostics,
    }
}
