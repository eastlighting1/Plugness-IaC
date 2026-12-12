//! Canonical YAML presentation shared by fmt and expanded export.
use iac_syntax::{
    Node, ScalarKind, Style, Value,
    cst::{Attachment, Cst, TokenKind},
};

pub fn order(kind: &str, path: &str) -> &'static str {
    match path {
        "" if kind == "PackMeta" => {
            "apiVersion kind name version description scope uses contentSha256"
        }
        "" => "apiVersion kind metadata spec",
        "metadata" => "name description",
        "spec" => match kind {
            "Project" => {
                "use include domains default_domain workcell classes backends requires limits approvals control retention hooks rules"
            }
            "Blueprint" => {
                "use purpose handle instructions class tools fence policy shield check budget egress web delegate links secrets shared knowledge cache requires domains on_unavailable rules"
            }
            "Policy" => "rules extensions",
            "Shield" => "on_flag input output",
            "Brief" => "required optional types template references from values",
            "Check" => "schema commands no_progress retries auto_accept extensions",
            "Connector" => {
                "type timeout code_sha256 driver target base_url auth root server transport cwd env tools"
            }
            "Egress" => "allow allow_ip ports max_response_bytes max_request_bytes requires",
            "Routes" => "intent hub",
            "Budget" => "limits pricing on_exhausted waiting_timeout",
            "Operations" => "dispatch scale",
            "Knowledge" => "sources chunking search pin max_file_bytes",
            "Cache" => "task_types ttl data_version max_entries",
            "Watch" => "export alarms",
            "Extension" => "type run timeout protocol mode env cwd code_sha256 startup_timeout",
            _ => "",
        },
        "spec.fence" => "fs paths net shell",
        "spec.input" if kind == "Shield" => "patterns max_bytes allowed_mime classifier",
        "spec.output" if kind == "Shield" => "pii external allowed_paths",
        "spec.input.patterns[]" => "id regex label action applies_to",
        "spec.commands[]" if kind == "Check" => "id run timeout cwd ok_exit",
        "spec.tools[]" if kind == "Connector" => {
            "name description input query method path params headers body argv output op returns max_rows max_bytes ok_exit write idempotency status"
        }
        "spec.intent" => "task_types keywords classify on_no_match",
        "spec.hub" => "routes queue_limit max_payload_bytes",
        "spec.limits" if kind == "Budget" => "session_usd task_usd domain_usd day_usd",
        "spec.dispatch" => "max_concurrent lease heartbeat policies",
        "spec.dispatch.policies[]" => "id blueprint min_queue",
        "spec.scale" => "max k interval idle_timeout retries",
        "spec.scale.retries" => "max backoff_base backoff_cap jitter_permille",
        "spec.sources[]" if kind == "Knowledge" => "id paths exclude",
        "spec.chunking" => "strategy max_lines overlap_lines",
        "spec.search" => "mode top_k min_score snippet_max_chars",
        "spec.export.otlp" => "enabled endpoint protocol headers interval",
        "spec.alarms[]" => "id metric op threshold window domain blueprint",
        "spec.rules[]" if kind == "Policy" => "id tool match decide reason",
        "spec.rules[]" => "id target when apply on_unavailable",
        "spec.rules[].apply" => "guardrails context tools output check policy shield budget watch",
        p if p.starts_with("spec.classes.") && !p.ends_with("rules[]") => "model effort max_turns",
        p if p.ends_with(".match")
            || p.ends_with(".all[]")
            || p.ends_with(".any[]")
            || p.ends_with(".not") =>
        {
            "argv path url arg all any not"
        }
        p if p.ends_with(".path") => "within glob",
        p if p.ends_with(".url") => "scheme host port path",
        p if p.ends_with(".arg") => "pointer equals in glob matches",
        _ => "",
    }
}
fn text(n: &Node) -> &str {
    if let Value::Scalar(s) = &n.value {
        &s.text
    } else {
        ""
    }
}
fn plain(s: &str) -> bool {
    if s.is_empty()
        || s.trim() != s
        || s.contains(['\n', '\r'])
        || s.starts_with([
            '-', '?', ':', ',', '[', ']', '{', '}', '#', '&', '*', '!', '|', '>', '\'', '"', '%',
            '@', '`',
        ])
        || s.contains(": ")
        || s.contains(" #")
        || s.ends_with(':')
    {
        return false;
    }
    let parsed = iac_syntax::parse(format!("value: {s}\n").as_bytes());
    parsed.is_valid() && parsed.documents.first().and_then(|n| match &n.value {Value::Mapping(m) if m.len()==1 => Some(&m[0].1), _=>None}).is_some_and(|n| matches!(&n.value, Value::Scalar(v) if v.kind == ScalarKind::String && v.text == s))
}
pub fn quoted(s: &str) -> String {
    if plain(s) && !matches!(s, "on" | "off") {
        s.into()
    } else {
        serde_json::to_string(s).unwrap()
    }
}
struct Render<'a> {
    cst: &'a Cst,
    out: String,
    kind: String,
}
impl Render<'_> {
    fn child_trivia(&self, id: usize) -> bool {
        self.cst.nodes[id].children.iter().any(|c| {
            !self.cst.nodes[*c].leading_trivia.is_empty()
                || !self.cst.nodes[*c].trailing_trivia.is_empty()
                || self.child_trivia(*c)
        })
    }
    fn trivia(&mut self, id: usize, leading: bool, indent: usize) {
        let ids = if leading {
            &self.cst.nodes[id].leading_trivia
        } else {
            &self.cst.nodes[id].trailing_trivia
        };
        for i in ids {
            let t = &self.cst.tokens[*i];
            if t.kind == TokenKind::BlankLine {
                if !self.out.is_empty() && !self.out.ends_with("\n\n") {
                    self.out.push('\n');
                }
            } else {
                if !leading
                    && !matches!(self.cst.nodes[id].style, Style::Literal | Style::Folded)
                    && self.out.ends_with('\n')
                {
                    self.out.pop();
                    self.out.push(' ');
                } else {
                    self.out.push_str(&" ".repeat(indent));
                }
                self.out
                    .push_str(self.cst.source[t.span.start..t.span.end].trim_end());
                self.out.push('\n');
            }
        }
    }
    fn scalar(&self, n: &Node) -> String {
        let Value::Scalar(s) = &n.value else {
            unreachable!()
        };
        if s.kind != ScalarKind::String {
            return s.text.clone();
        }
        if n.style == Style::SingleQuoted && s.text.contains('\\') {
            return format!("'{}'", s.text.replace('\'', "''"));
        }
        quoted(&s.text)
    }
    fn inline(&self, n: &Node, path: &str) -> Option<String> {
        match &n.value {
            Value::Scalar(s) if !s.text.contains('\n') && n.style != Style::Literal => {
                Some(self.scalar(n))
            }
            Value::Sequence(a) if a.is_empty() => Some("[]".into()),
            Value::Mapping(m) if m.is_empty() => Some("{}".into()),
            Value::Sequence(a) if n.style == Style::Flow => Some(format!(
                "[{}]",
                a.iter()
                    .map(|v| self.inline(v, &format!("{path}[]")))
                    .collect::<Option<Vec<_>>>()?
                    .join(", ")
            )),
            Value::Mapping(m) if n.style == Style::Flow => {
                let keys: Vec<_> = order(&self.kind, path).split_whitespace().collect();
                let mut fields: Vec<_> = m.iter().collect();
                fields.sort_by_key(|(k, _)| {
                    keys.iter()
                        .position(|x| *x == text(k))
                        .unwrap_or(keys.len())
                });
                Some(format!(
                    "{{{}}}",
                    fields
                        .into_iter()
                        .map(|(k, v)| Some(format!(
                            "{}: {}",
                            self.scalar(k),
                            self.inline(
                                v,
                                &if path.is_empty() {
                                    text(k).into()
                                } else {
                                    format!("{path}.{}", text(k))
                                }
                            )?
                        )))
                        .collect::<Option<Vec<_>>>()?
                        .join(", ")
                ))
            }
            _ => None,
        }
    }
    fn value(&mut self, n: &Node, id: usize, indent: usize, path: &str, prefix: &str) {
        let block_container = matches!(&n.value,Value::Mapping(m) if !m.is_empty())
            || matches!(&n.value,Value::Sequence(a) if !a.is_empty());
        if !block_container {
            self.trivia(id, true, indent);
        }
        if let Some(s) = self.inline(n, path).filter(|_| !self.child_trivia(id)) {
            if block_container {
                self.trivia(id, true, indent);
            }
            self.out.push_str(&" ".repeat(indent));
            self.out.push_str(prefix);
            self.out.push_str(&s);
            self.out.push('\n');
            self.trivia(id, false, indent);
            return;
        }
        if let Value::Scalar(s) = &n.value {
            self.out.push_str(&" ".repeat(indent));
            self.out.push_str(prefix);
            self.out.push_str(if s.text.ends_with("\n\n") {
                "|+\n"
            } else if s.text.ends_with('\n') {
                "|\n"
            } else {
                "|-\n"
            });
            for line in s.text.split_terminator('\n') {
                self.out.push_str(&" ".repeat(indent + 2));
                self.out.push_str(line);
                self.out.push('\n');
            }
            self.trivia(id, false, indent);
            return;
        }
        if !prefix.is_empty() {
            self.out.push_str(&" ".repeat(indent));
            self.out.push_str(prefix.trim_end());
            self.out.push('\n');
        }
        let base = indent + if prefix.is_empty() { 0 } else { 2 };
        self.trivia(id, true, base);
        match &n.value {
            Value::Mapping(m) => {
                let children = &self.cst.nodes[id].children;
                let mut indices: Vec<_> = (0..m.len()).collect();
                let keys: Vec<_> = order(&self.kind, path).split_whitespace().collect();
                indices.sort_by_key(|i| {
                    keys.iter()
                        .position(|k| *k == text(&m[*i].0))
                        .unwrap_or(keys.len())
                });
                for i in indices {
                    let (k, v) = &m[i];
                    let kid = children[i * 2];
                    let vid = children[i * 2 + 1];
                    self.trivia(kid, true, base);
                    self.trivia(kid, false, base);
                    let next = if path.is_empty() {
                        text(k).into()
                    } else {
                        format!("{path}.{}", text(k))
                    };
                    self.value(v, vid, base, &next, &format!("{}: ", self.scalar(k)));
                }
            }
            Value::Sequence(a) => {
                for (i, v) in a.iter().enumerate() {
                    self.value(
                        v,
                        self.cst.nodes[id].children[i],
                        base,
                        &format!("{path}[]"),
                        "- ",
                    );
                }
            }
            _ => unreachable!(),
        }
        self.trivia(id, false, indent);
    }
}
/// Parse failures are returned unchanged to the caller, which emits diagnostics.
pub fn format(bytes: &[u8]) -> Result<String, Vec<iac_syntax::Diagnostic>> {
    let parsed = iac_syntax::parse(bytes);
    if !parsed.is_valid() {
        return Err(parsed.diagnostics);
    }
    let cst = parsed.cst.as_ref().expect("valid CST");
    let mut r = Render {
        cst,
        out: String::new(),
        kind: String::new(),
    };
    for (i, n) in parsed.documents.iter().enumerate() {
        if i > 0 {
            r.out.push_str("---\n");
        }
        r.kind = if let Value::Mapping(m) = &n.value {
            m.iter()
                .find(|(k, _)| text(k) == "kind")
                .map(|(_, v)| text(v))
                .unwrap_or("")
                .into()
        } else {
            String::new()
        };
        r.value(n, cst.roots[i], 0, "", "");
    }
    for t in &cst.tokens {
        if t.attachment == Attachment::Stream && t.kind == TokenKind::Comment {
            r.out
                .push_str(&" ".repeat(t.position.column.saturating_sub(1)));
            r.out
                .push_str(cst.source[t.span.start..t.span.end].trim_end());
            r.out.push('\n');
        }
    }
    Ok(r.out.trim_start_matches('\n').to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonical_comments_and_idempotence() {
        let input = "kind: Blueprint\r\n# api comment\r\napiVersion: plugness/v1alpha1\r\nmetadata: {name: worker}\r\nspec:\r\n    tools: [Read, Write] # trailing\r\n    purpose: 'hello'\r\n    instructions: |-\r\n      do # literal\r\n";
        let result = format(input.as_bytes()).unwrap();
        assert!(result.starts_with("# api comment\napiVersion:"));
        assert!(result.contains("# trailing"));
        assert!(result.contains("do # literal"));
        assert_eq!(format(result.as_bytes()).unwrap(), result);
        assert_eq!(
            iac_syntax::parse(input.as_bytes()).documents.len(),
            iac_syntax::parse(result.as_bytes()).documents.len()
        );
    }
    #[test]
    fn scalars_keep_types() {
        for s in ["true", "1", "null", "a: b", "#hi", "on", "off", "plain"] {
            let q = quoted(s);
            let p = iac_syntax::parse(format!("a: {q}").as_bytes());
            assert!(p.is_valid());
            let Value::Mapping(m) = &p.documents[0].value else {
                panic!()
            };
            assert!(
                matches!(&m[0].1.value,Value::Scalar(v) if v.kind==ScalarKind::String && v.text==s)
            );
        }
    }
}
