//! Lossless syntax stream plus the data tree's concrete node/trivia ownership.
//! Built only from a successfully parsed stream. Formatting policy is separate.
use crate::{Node, Position, Style, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Document,
    MappingKey,
    MappingValue,
    SequenceItem,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Scalar,
    Sequence,
    Mapping,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Syntax,
    Scalar,
    Comment,
    BlankLine,
    Whitespace,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attachment {
    Leading(usize),
    Trailing(usize),
    Stream,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub span: Span,
    pub position: Position,
    pub kind: TokenKind,
    pub attachment: Attachment,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConcreteNode {
    pub kind: NodeKind,
    pub position: Position,
    pub style: Style,
    pub role: Role,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub leading_trivia: Vec<usize>,
    pub trailing_trivia: Vec<usize>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cst {
    pub source: String,
    pub roots: Vec<usize>,
    pub nodes: Vec<ConcreteNode>,
    /// Ordered, nonoverlapping spans partition the complete BOM-stripped input.
    pub tokens: Vec<Token>,
}
#[derive(Clone, Copy)]
struct Line {
    start: usize,
    end: usize,
    next: usize,
    indent: usize,
}

fn lines(source: &str) -> Vec<Line> {
    let bytes = source.as_bytes();
    let mut result = Vec::new();
    let mut start = 0;
    while start < bytes.len() {
        let mut end = start;
        while end < bytes.len() && !matches!(bytes[end], b'\r' | b'\n') {
            end += 1;
        }
        let next = if bytes.get(end) == Some(&b'\r') && bytes.get(end + 1) == Some(&b'\n') {
            end + 2
        } else if end < bytes.len() {
            end + 1
        } else {
            end
        };
        let indent = bytes[start..end].iter().take_while(|b| **b == b' ').count();
        result.push(Line {
            start,
            end,
            next,
            indent,
        });
        start = next;
    }
    result.push(Line {
        start,
        end: start,
        next: start,
        indent: 0,
    });
    result
}
fn quoted_end(source: &str, start: usize, double: bool) -> usize {
    let bytes = source.as_bytes();
    let mut index = start + 1;
    while index < bytes.len() {
        if double && bytes[index] == b'\\' {
            index = (index + 2).min(bytes.len());
            continue;
        }
        if bytes[index] == if double { b'"' } else { b'\'' } {
            if !double && bytes.get(index + 1) == Some(&b'\'') {
                index += 2;
                continue;
            }
            return index + 1;
        }
        index += 1;
    }
    source.len()
}
fn block_spans(
    source: &str,
    table: &[Line],
    start: usize,
    base: usize,
    line_index: usize,
) -> Vec<Span> {
    let header = table[line_index];
    let bytes = source.as_bytes();
    let mut indicator_end = start + 1;
    let mut explicit = None;
    while indicator_end < header.end && matches!(bytes[indicator_end], b'+' | b'-' | b'1'..=b'9') {
        if bytes[indicator_end].is_ascii_digit() {
            explicit = Some(base + usize::from(bytes[indicator_end] - b'0'));
        }
        indicator_end += 1;
    }
    let content_start = header.next;
    let mut indent = explicit;
    let mut end = content_start;
    for line in table.iter().skip(line_index + 1) {
        if line.start == line.next {
            break;
        }
        let blank = source[line.start..line.end]
            .trim_matches([' ', '\t'])
            .is_empty();
        if !blank {
            let required = match indent {
                Some(n) => n,
                None if line.indent > base => {
                    indent = Some(line.indent);
                    line.indent
                }
                None => break,
            };
            if line.indent < required {
                break;
            }
        }
        end = line.next;
    }
    let mut result = vec![Span {
        start,
        end: indicator_end,
    }];
    if end > content_start {
        result.push(Span {
            start: content_start,
            end,
        });
    }
    result
}

impl Cst {
    pub fn from_source(source: &str, documents: &[Node]) -> Self {
        let table = lines(source);
        let mut result = Self {
            source: source.into(),
            roots: Vec::new(),
            nodes: Vec::new(),
            tokens: Vec::new(),
        };
        let mut protected = Vec::new();
        for node in documents {
            let id = result.visit(node, None, Role::Document, 0, &table, &mut protected);
            result.roots.push(id);
        }
        // Parser traversal and mapping vectors are in source order.
        let mut position = Position {
            line: 1,
            column: 1,
            offset: 0,
        };
        let mut previous_cr = false;
        let mut cursor = 0;
        let mut shield = 0;
        let mut line_index = 0;
        let ordered: Vec<_> = result
            .nodes
            .iter()
            .enumerate()
            .map(|(id, node)| (node.position.offset, id))
            .collect();
        // Traversal order breaks ties in favor of a key/value over its container.
        let mut previous = 0;
        let mut scalar_end_line: Vec<_> = result.nodes.iter().map(|n| n.position.line).collect();
        while cursor < source.len() {
            while line_index + 1 < table.len() && table[line_index + 1].start <= cursor {
                line_index += 1;
            }
            while shield < protected.len() && protected[shield].0.end <= cursor {
                shield += 1;
            }
            let line = table[line_index];
            let (end, kind, owner) =
                if shield < protected.len() && protected[shield].0.start == cursor {
                    (
                        protected[shield].0.end,
                        TokenKind::Scalar,
                        Some(protected[shield].1),
                    )
                } else if cursor == line.start
                    && source[line.start..line.end]
                        .trim_matches([' ', '\t'])
                        .is_empty()
                {
                    (line.next, TokenKind::BlankLine, None)
                } else if source.as_bytes()[cursor] == b'#'
                    && (cursor == line.start || source.as_bytes()[cursor - 1].is_ascii_whitespace())
                {
                    (line.end, TokenKind::Comment, None)
                } else {
                    let whitespace = source.as_bytes()[cursor].is_ascii_whitespace();
                    let mut end = cursor + source[cursor..].chars().next().unwrap().len_utf8();
                    while end < source.len()
                        && end < line.next
                        && !(shield < protected.len() && protected[shield].0.start == end)
                    {
                        let byte = source.as_bytes()[end];
                        if byte.is_ascii_whitespace() != whitespace
                            || (byte == b'#'
                                && (end == line.start
                                    || source.as_bytes()[end - 1].is_ascii_whitespace()))
                        {
                            break;
                        }
                        end += source[end..].chars().next().unwrap().len_utf8();
                    }
                    (
                        end,
                        if whitespace {
                            TokenKind::Whitespace
                        } else {
                            TokenKind::Syntax
                        },
                        None,
                    )
                };
            while previous < ordered.len() && ordered[previous].0 <= cursor {
                previous += 1;
            }
            let attachment = if let Some(owner) = owner {
                Attachment::Trailing(owner)
            } else if matches!(kind, TokenKind::Comment | TokenKind::BlankLine) {
                let preceding = previous.checked_sub(1).map(|i| ordered[i].1);
                if kind == TokenKind::Comment
                    && preceding.is_some_and(|id| scalar_end_line[id] == position.line)
                {
                    Attachment::Trailing(preceding.unwrap())
                } else if let Some((_, id)) = ordered.get(previous) {
                    Attachment::Leading(*id)
                } else {
                    Attachment::Stream
                }
            } else {
                Attachment::Stream
            };
            let token_id = result.tokens.len();
            if matches!(kind, TokenKind::Comment | TokenKind::BlankLine) {
                match attachment {
                    Attachment::Leading(id) => result.nodes[id].leading_trivia.push(token_id),
                    Attachment::Trailing(id) => result.nodes[id].trailing_trivia.push(token_id),
                    Attachment::Stream => (),
                }
            }
            result.tokens.push(Token {
                span: Span { start: cursor, end },
                position,
                kind,
                attachment,
            });
            for c in source[cursor..end].chars() {
                if c == '\n' && previous_cr {
                    previous_cr = false;
                } else if matches!(c, '\r' | '\n') {
                    position.line += 1;
                    position.column = 1;
                    previous_cr = c == '\r';
                } else {
                    position.column += 1;
                    previous_cr = false;
                }
            }
            position.offset = end;
            if let Some(owner) = owner {
                scalar_end_line[owner] = position.line;
            }
            cursor = end;
        }
        result
    }
    fn visit(
        &mut self,
        node: &Node,
        parent: Option<usize>,
        role: Role,
        base: usize,
        lines: &[Line],
        protected: &mut Vec<(Span, usize)>,
    ) -> usize {
        let id = self.nodes.len();
        let kind = match &node.value {
            Value::Scalar(_) => NodeKind::Scalar,
            Value::Sequence(_) => NodeKind::Sequence,
            Value::Mapping(_) => NodeKind::Mapping,
        };
        self.nodes.push(ConcreteNode {
            kind,
            position: node.position,
            style: node.style,
            role,
            parent,
            children: Vec::new(),
            leading_trivia: Vec::new(),
            trailing_trivia: Vec::new(),
        });
        if let Some(parent) = parent {
            self.nodes[parent].children.push(id);
        }
        match &node.value {
            Value::Scalar(_) => {
                let start = node.position.offset;
                match node.style {
                    Style::SingleQuoted | Style::DoubleQuoted => protected.push((
                        Span {
                            start,
                            end: quoted_end(&self.source, start, node.style == Style::DoubleQuoted),
                        },
                        id,
                    )),
                    Style::Literal | Style::Folded => {
                        for span in block_spans(
                            &self.source,
                            lines,
                            start,
                            base,
                            node.position.line.saturating_sub(1),
                        ) {
                            protected.push((span, id));
                        }
                    }
                    _ => (),
                }
            }
            Value::Sequence(items) => {
                for child in items {
                    self.visit(
                        child,
                        Some(id),
                        Role::SequenceItem,
                        node.position.column.saturating_sub(1),
                        lines,
                        protected,
                    );
                }
            }
            Value::Mapping(items) => {
                for (key, value) in items {
                    self.visit(
                        key,
                        Some(id),
                        Role::MappingKey,
                        key.position.column.saturating_sub(1),
                        lines,
                        protected,
                    );
                    self.visit(
                        value,
                        Some(id),
                        Role::MappingValue,
                        key.position.column.saturating_sub(1),
                        lines,
                        protected,
                    );
                }
            }
        }
        id
    }
    pub fn text(&self, token: &Token) -> &str {
        &self.source[token.span.start..token.span.end]
    }
    pub fn reconstruct(&self) -> String {
        self.tokens.iter().map(|token| self.text(token)).collect()
    }
}
