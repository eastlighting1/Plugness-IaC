//! Structural surface additions. Target resolution/effect generation is 4.6.
use crate::{Diagnostic, field, scalar_text};
use iac_syntax::{Node, ScalarKind, Value};
use std::collections::BTreeSet;

struct Check<'a> {
    file: &'a str,
    errors: Vec<Diagnostic>,
}
impl Check<'_> {
    fn error(&mut self, code: &'static str, node: &Node, path: &str, message: impl Into<String>) {
        let mut diagnostic = Diagnostic::new(code, self.file, path, message, node.position);
        if code == "PLG-3106" && matches!(&node.value,Value::Scalar(s) if s.kind==ScalarKind::Null)
        {
            diagnostic.hint = Some("omit the key".into());
        }
        self.errors.push(diagnostic);
    }
    fn string<'a>(&mut self, node: &'a Node, path: &str) -> Option<&'a str> {
        if let Value::Scalar(s) = &node.value {
            if s.kind == ScalarKind::String {
                return Some(&s.text);
            }
        }
        self.error(
            "PLG-3106",
            node,
            path,
            format!("{path} must be of type string"),
        );
        None
    }
    fn closed(&mut self, node: &Node, path: &str, keys: &[&str]) -> bool {
        let Value::Mapping(items) = &node.value else {
            self.error(
                "PLG-3106",
                node,
                path,
                format!("{path} must be of type object"),
            );
            return false;
        };
        for (key, _) in items {
            let name = scalar_text(key).unwrap_or("");
            if !keys.contains(&name) {
                let mut e = Diagnostic::new(
                    "PLG-3104",
                    self.file,
                    format!("{path}.{name}"),
                    format!("unknown key \"{name}\" at {path}"),
                    key.position,
                );
                e.hint = Some(crate::hints::unknown_key(
                    name,
                    &keys.iter().map(|s| (*s).into()).collect::<Vec<_>>(),
                ));
                self.errors.push(e)
            }
        }
        true
    }
    fn list<'a>(&mut self, node: &'a Node, path: &str, min: usize, max: usize) -> Vec<&'a Node> {
        match &node.value {
            Value::Sequence(items) => {
                if !(min..=max).contains(&items.len()) {
                    self.error(
                        "PLG-3107",
                        node,
                        path,
                        format!("{path} must have {min} to {max} items"),
                    );
                }
                items.iter().collect()
            }
            Value::Mapping(items)
                if items
                    .iter()
                    .any(|(k, _)| matches!(scalar_text(k), Some("$append" | "$prepend"))) =>
            {
                self.closed(node, path, &["$append", "$prepend"]);
                let mut result = Vec::new();
                for (key, value) in items {
                    if matches!(scalar_text(key), Some("$append" | "$prepend")) {
                        if !matches!(value.value, Value::Sequence(_)) {
                            self.error(
                                "PLG-3106",
                                value,
                                &format!("{path}.{}", scalar_text(key).unwrap()),
                                "append/prepend value must be an array",
                            );
                        } else {
                            result.extend(self.list(
                                value,
                                &format!("{path}.{}", scalar_text(key).unwrap()),
                                0,
                                max,
                            ));
                        }
                    }
                }
                if result.len() > max {
                    self.error("PLG-3107", node, path, "too many appended/prepended items")
                };
                result
            }
            _ => {
                self.error(
                    "PLG-3106",
                    node,
                    path,
                    format!("{path} must be of type array"),
                );
                Vec::new()
            }
        }
    }
    fn enumeration(&mut self, node: &Node, path: &str, values: &[&str]) {
        if let Some(value) = self.string(node, path) {
            if !values.contains(&value) {
                let mut e = Diagnostic::new(
                    "PLG-3111",
                    self.file,
                    path,
                    format!("{path}: value \"{value}\" is not in the enumeration"),
                    node.position,
                );
                e.hint = Some(crate::hints::unknown_key(
                    value,
                    &values.iter().map(|s| (*s).into()).collect::<Vec<_>>(),
                ));
                self.errors.push(e)
            }
        }
    }
    fn typed(&mut self, node: &Node, path: &str, type_name: &str) {
        if let Some(value) = self.string(node, path) {
            let valid = match type_name {
                "Name" => value.parse::<plugness_types::Name>().is_ok(),
                "Handle" => value.parse::<plugness_types::Handle>().is_ok(),
                "ProjectPath" => value.parse::<plugness_types::ProjectPath>().is_ok(),
                "FileUri" => value
                    .strip_prefix("file://")
                    .is_some_and(|p| p.parse::<plugness_types::ProjectPath>().is_ok()),
                "ToolName" => {
                    (1..=128).contains(&value.chars().count())
                        && !value.chars().any(|c| c.is_control() || c.is_whitespace())
                }
                "FieldName" => (1..=128).contains(&value.chars().count()) && !value.contains('\0'),
                "RuleId" => {
                    (1..=40).contains(&value.len())
                        && value.as_bytes()[0].is_ascii_alphanumeric()
                        && value.bytes().all(|b| {
                            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-')
                        })
                }
                _ => !value.is_empty(),
            };
            if value.contains("${")
                && matches!(type_name, "Name" | "Handle" | "ProjectPath" | "FileUri")
            {
                let mut e = Diagnostic::new(
                    "PLG-3107",
                    self.file,
                    path,
                    "environment variables are not interpolated",
                    node.position,
                );
                e.hint =
                    Some("environment variables are not interpolated; use secret://name".into());
                self.errors.push(e)
            } else if !valid {
                self.error(
                    "PLG-3107",
                    node,
                    path,
                    format!("{path}: value violates {type_name}"),
                );
            }
        }
    }
    fn typed_list(&mut self, node: &Node, path: &str, type_name: &str) {
        for (i, item) in self.list(node, path, 0, 8192).into_iter().enumerate() {
            self.typed(item, &format!("{path}[{i}]"), type_name)
        }
    }
    fn required(&mut self, node: &Node, path: &str, keys: &[&str]) {
        for key in keys {
            if field(node, key).is_none() {
                self.error(
                    "PLG-3105",
                    node,
                    &format!("{path}.{key}"),
                    format!("required key \"{key}\" is missing at {path}"),
                );
            }
        }
    }
    fn core(&mut self, kind: &str, node: &Node, path: &str) {
        if let Err(errors) = crate::validation::validate_spec(kind, node, self.file, true) {
            for mut e in errors {
                if kind == "Policy" && e.code == "PLG-3106" && e.key_path.ends_with(".match") {
                    e.code = "PLG-3107";
                }
                e.key_path = format!(
                    "{path}{}",
                    e.key_path.strip_prefix("spec").unwrap_or(&e.key_path)
                );
                self.errors.push(e);
            }
        }
    }
    fn phase(&mut self, node: &Node, path: &str, when: &str) {
        let allowed: &[&str] = match when {
            "before_assignment" => &["guardrails", "context", "tools", "output"],
            "before_turn" => &["budget"],
            "on_input" | "after_tool" => &["shield"],
            "before_tool" => &["guardrails", "policy"],
            "on_complete" => &["output", "check"],
            "on_period" => &["watch"],
            _ => return,
        };
        if let Value::Mapping(items) = &node.value {
            for (key, value) in items {
                let name = scalar_text(key).unwrap_or("");
                if !allowed.contains(&name)
                    && [
                        "guardrails",
                        "context",
                        "tools",
                        "output",
                        "check",
                        "policy",
                        "shield",
                        "budget",
                        "watch",
                    ]
                    .contains(&name)
                {
                    self.error(
                        "PLG-3114",
                        key,
                        &format!("{path}.{name}"),
                        format!("key \"{name}\" is not valid for when {when}"),
                    );
                }
                if name == "shield" {
                    for (direction, phase) in [("input", "on_input"), ("output", "after_tool")] {
                        if let Some(child) = field(value, direction) {
                            if when != phase {
                                self.error(
                                    "PLG-3114",
                                    child,
                                    &format!("{path}.shield.{direction}"),
                                    format!("shield.{direction} is not valid for when {when}"),
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    fn apply(&mut self, node: &Node, path: &str) {
        if !self.closed(
            node,
            path,
            &[
                "guardrails",
                "context",
                "tools",
                "output",
                "check",
                "policy",
                "shield",
                "budget",
                "watch",
            ],
        ) {
            return;
        }
        let Value::Mapping(items) = &node.value else {
            return;
        };
        if items.is_empty() {
            self.error(
                "PLG-3107",
                node,
                path,
                "apply must contain at least one key",
            )
        }
        for (key, value) in items {
            let name = scalar_text(key).unwrap_or("");
            let p = format!("{path}.{name}");
            if matches!(&value.value,Value::Mapping(m) if m.is_empty()) {
                self.error(
                    "PLG-3107",
                    value,
                    &p,
                    "apply group must contain at least one key",
                );
            }
            match name {
                "guardrails" => {
                    if !self.closed(
                        value,
                        &p,
                        &[
                            "file_access",
                            "paths",
                            "network",
                            "shell",
                            "web",
                            "egress",
                            "enforcement",
                        ],
                    ) {
                        continue;
                    }
                    for (key, values) in [
                        ("file_access", &["read_only", "workcell", "paths"][..]),
                        ("network", &["off", "egress"][..]),
                        ("shell", &["on", "off"][..]),
                        ("web", &["on", "off"][..]),
                        ("enforcement", &["required", "L1", "L2", "L3"][..]),
                    ] {
                        if let Some(n) = field(value, key) {
                            self.enumeration(n, &format!("{p}.{key}"), values)
                        }
                    }
                    if let Some(n) = field(value, "paths") {
                        self.typed_list(n, &format!("{p}.paths"), "ProjectPath")
                    }
                    if let Some(n) = field(value, "egress") {
                        self.typed(n, &format!("{p}.egress"), "Name")
                    }
                    if let Some(n) = field(value, "enforcement") {
                        if !["file_access", "paths", "shell", "network", "web", "egress"]
                            .iter()
                            .any(|key| field(value, key).is_some())
                        {
                            self.error(
                                "PLG-3114",
                                n,
                                &format!("{p}.enforcement"),
                                "enforcement needs a guardrail key",
                            );
                        }
                    }
                }
                "context" => {
                    if self.closed(value, &p, &["references", "brief"]) {
                        if let Some(n) = field(value, "references") {
                            self.typed_list(n, &format!("{p}.references"), "FileUri")
                        };
                        if let Some(n) = field(value, "brief") {
                            self.typed(n, &format!("{p}.brief"), "Name")
                        }
                    }
                }
                "tools" | "output" => {
                    let (key, t) = if name == "tools" {
                        ("references", "ToolName")
                    } else {
                        ("required_fields", "FieldName")
                    };
                    if self.closed(value, &p, &[key]) {
                        if let Some(n) = field(value, key) {
                            self.typed_list(n, &format!("{p}.{key}"), t)
                        }
                    }
                }
                "check" | "budget" => {
                    if self.closed(value, &p, &["reference"]) {
                        if let Some(n) = field(value, "reference") {
                            self.typed(n, &format!("{p}.reference"), "Name")
                        }
                    }
                }
                "policy" => {
                    if self.closed(value, &p, &["rules"]) {
                        self.core("Policy", value, &p)
                    }
                }
                "shield" => {
                    if self.closed(value, &p, &["references", "input", "output"]) {
                        if let Some(n) = field(value, "references") {
                            self.typed_list(n, &format!("{p}.references"), "Name")
                        }
                        if let Some(n) = field(value, "input") {
                            self.closed(n, &format!("{p}.input"), &["patterns"]);
                        }
                        if let Some(n) = field(value, "output") {
                            if self.closed(n, &format!("{p}.output"), &["pii"]) {
                                if let Some(pii) = field(n, "pii") {
                                    self.closed(pii, &format!("{p}.output.pii"), &["patterns"]);
                                }
                            }
                        }
                        let mut projection = value.clone();
                        if let Value::Mapping(items) = &mut projection.value {
                            items.retain(|(k, _)| scalar_text(k) != Some("references"));
                        }
                        self.core("Shield", &projection, &p);
                    }
                }
                "watch" => {
                    if self.closed(value, &p, &["alarms"]) {
                        if let Some(n) = field(value, "alarms") {
                            for alarm in self.list(n, &format!("{p}.alarms"), 0, 8192) {
                                if let Some(blueprint) = field(alarm, "blueprint") {
                                    self.error(
                                        "PLG-3104",
                                        blueprint,
                                        &format!("{p}.alarms.blueprint"),
                                        "blueprint is supplied by the rule target",
                                    )
                                }
                            }
                        }
                        self.core("Watch", value, &p)
                    }
                }
                _ => (),
            }
        }
    }
}
pub fn validate_additions(kind: &str, spec: &Node, file: &str) -> Vec<Diagnostic> {
    if !matches!(kind, "Project" | "Blueprint") {
        return Vec::new();
    }
    let mut check = Check {
        file,
        errors: Vec::new(),
    };
    if let Some(use_node) = field(spec, "use") {
        let mut seen = BTreeSet::new();
        for (i, node) in check
            .list(use_node, "spec.use", 1, 64)
            .into_iter()
            .enumerate()
        {
            let path = format!("spec.use[{i}]");
            if let Some(value) = check.string(node, &path) {
                let value = value.to_owned();
                let code = if !value.starts_with("plugness:pack/") && value.contains(':') {
                    Some("PLG-1401")
                } else if value.starts_with("plugness:pack/") && !value.contains('@') {
                    Some("PLG-1101")
                } else {
                    let valid = value
                        .strip_prefix("plugness:pack/")
                        .and_then(|s| s.split_once('@'))
                        .is_some_and(|(n, v)| {
                            n.parse::<plugness_types::Name>().is_ok()
                                && !v.is_empty()
                                && !v.starts_with('0')
                                && v.bytes().all(|b| b.is_ascii_digit())
                        });
                    if !valid || !seen.insert(value.clone()) {
                        Some("PLG-3107")
                    } else {
                        None
                    }
                };
                if let Some(code) = code {
                    check.error(
                        code,
                        node,
                        &path,
                        match code {
                            "PLG-1401" => format!("remote import \"{value}\" is not allowed"),
                            "PLG-1101" => format!("pack reference \"{value}\" has no version"),
                            _ => format!("{path}: malformed or duplicate pack reference"),
                        },
                    );
                }
            }
        }
    }
    if kind == "Project" {
        if let Some(include) = field(spec, "include") {
            for (i, node) in check
                .list(include, "spec.include", 0, 1024)
                .into_iter()
                .enumerate()
            {
                let path = format!("spec.include[{i}]");
                if let Some(value) = check.string(node, &path) {
                    if let Err(error) = iac_loader::secure::validate_path(value) {
                        let mut diagnostic =
                            Diagnostic::new("PLG-3107", file, &path, error.message, node.position);
                        diagnostic.hint = error.hint;
                        check.errors.push(diagnostic)
                    }
                }
            }
        }
    }
    if let Some(rules) = field(spec, "rules") {
        let mut ids = BTreeSet::new();
        for (i, rule) in check
            .list(rules, "spec.rules", 1, 256)
            .into_iter()
            .enumerate()
        {
            let path = format!("spec.rules[{i}]");
            if !check.closed(
                rule,
                &path,
                &["id", "target", "when", "apply", "on_unavailable"],
            ) {
                continue;
            }
            check.required(rule, &path, &["id", "when", "apply"]);
            if kind == "Project" {
                check.required(rule, &path, &["target"])
            }
            if let Some(id) = field(rule, "id") {
                check.typed(id, &format!("{path}.id"), "RuleId");
                if let Some(id_text) = scalar_text(id) {
                    if !ids.insert(id_text) {
                        check.error(
                            "PLG-3109",
                            id,
                            &format!("{path}.id"),
                            format!("Rule \"{id_text}\" is defined twice"),
                        )
                    }
                }
            }
            if let Some(when) = field(rule, "when") {
                check.enumeration(
                    when,
                    &format!("{path}.when"),
                    &[
                        "before_assignment",
                        "before_turn",
                        "on_input",
                        "before_tool",
                        "after_tool",
                        "on_complete",
                        "on_period",
                    ],
                )
            }
            if let Some(on) = field(rule, "on_unavailable") {
                check.enumeration(
                    on,
                    &format!("{path}.on_unavailable"),
                    &["reject_assignment", "warn"],
                )
            }
            if let Some(target) = field(rule, "target") {
                let p = format!("{path}.target");
                if check.closed(target, &p, &["role", "blueprint", "handle"]) {
                    if let Value::Mapping(items) = &target.value {
                        if items.len() != 1 {
                            check.error(
                                "PLG-3107",
                                target,
                                &p,
                                "target needs exactly one of role, blueprint or handle",
                            )
                        }
                        for (k, v) in items {
                            let key = scalar_text(k).unwrap_or("");
                            check.typed(
                                v,
                                &format!("{p}.{key}"),
                                match key {
                                    "blueprint" => "Name",
                                    "handle" => "Handle",
                                    _ => "text",
                                },
                            );
                        }
                    }
                }
            }
            if let Some(apply) = field(rule, "apply") {
                if let Some(when) = field(rule, "when").and_then(scalar_text) {
                    check.phase(apply, &format!("{path}.apply"), when);
                }
                check.apply(apply, &format!("{path}.apply"));
            }
        }
    }
    check.errors
}
