//! Explicit surface references only: no core defaults are injected here.
use crate::{Diagnostic, Layer, Resource, position_at};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Enumerate values written in a list or its surface append/prepend operations.
/// Paths retain the operation key so diagnostics point into the original AST.
fn items<'a>(value: &'a Value, path: &str) -> Vec<(&'a Value, String)> {
    if let Some(array) = value.as_array() {
        return array
            .iter()
            .enumerate()
            .map(|(i, v)| (v, format!("{path}[{i}]")))
            .collect();
    }
    let mut result = Vec::new();
    for operation in ["$prepend", "$append"] {
        if let Some(array) = value.get(operation).and_then(Value::as_array) {
            result.extend(
                array
                    .iter()
                    .enumerate()
                    .map(|(i, v)| (v, format!("{path}.{operation}[{i}]"))),
            );
        }
    }
    result
}

fn catalog(resources: &[Resource]) -> BTreeMap<(&str, &str), &Resource> {
    let mut targets = BTreeMap::new();
    // Supplied packs participate without being fetched or expanded. Later pack
    // entries win within that layer; a project declaration takes precedence.
    for project in [false, true] {
        for resource in resources {
            // Default fragments contribute fields, never a named resource.
            if resource.name == "pack-defaults" && matches!(resource.layer, Layer::Pack(_)) {
                continue;
            }
            if matches!(resource.layer, Layer::Project) == project {
                targets.insert((resource.kind.as_str(), resource.name.as_str()), resource);
            }
        }
    }
    targets
}

fn domains(resources: &[Resource]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for project in [false, true] {
        for resource in resources
            .iter()
            .filter(|r| r.kind == "Project" && matches!(r.layer, Layer::Project) == project)
        {
            let Some(value) = resource.spec.get("domains") else {
                continue;
            };
            // A plain domain array replaces the earlier declared set; a surface
            // append/prepend operation adds candidates to the supplied base.
            if value.is_array() {
                names.clear();
            }
            names.extend(
                items(value, "spec.domains")
                    .into_iter()
                    .filter_map(|(domain, _)| {
                        domain
                            .get("id")
                            .and_then(Value::as_str)
                            .or_else(|| domain.as_str())
                            .map(str::to_owned)
                    }),
            );
        }
    }
    names
}

struct Checker<'a> {
    targets: BTreeMap<(&'a str, &'a str), &'a Resource>,
    domains: BTreeSet<String>,
    errors: Vec<Diagnostic>,
}
impl Checker<'_> {
    fn reference(&mut self, resource: &Resource, kind: &str, value: &Value, path: &str, key: bool) {
        let Some(name) = value.as_str() else { return };
        if self.targets.contains_key(&(kind, name)) {
            return;
        }
        let actual = self
            .targets
            .keys()
            .filter(|(_, n)| *n == name)
            .map(|(k, _)| *k)
            .next();
        let (code, message) = if let Some(actual) = actual {
            (
                "PLG-4003",
                format!("\"{name}\" referenced at {path} is a {actual}, expected {kind}"),
            )
        } else {
            (
                "PLG-4001",
                format!("{kind} \"{name}\" referenced at {path} does not exist"),
            )
        };
        let mut error = Diagnostic::new(
            code,
            &resource.file,
            path,
            message,
            position_at(&resource.source, path, key),
        );
        if actual.is_none() {
            let candidates = self
                .targets
                .keys()
                .filter(|(k, _)| *k == kind)
                .map(|(_, n)| (*n).to_owned())
                .collect::<Vec<_>>();
            error.hint = Some(crate::hints::reference_hint(name, &candidates));
        }
        self.errors.push(error);
    }
    fn list(&mut self, resource: &Resource, kind: &str, value: &Value, path: &str) {
        for (value, path) in items(value, path) {
            self.reference(resource, kind, value, &path, false);
        }
    }
    fn domain(&mut self, resource: &Resource, value: &Value, path: &str) {
        let Some(name) = value.as_str() else { return };
        if self.domains.contains(name) {
            return;
        }
        let mut error = Diagnostic::new(
            "PLG-4004",
            &resource.file,
            path,
            format!("domain \"{name}\" referenced at {path} is not declared"),
            position_at(&resource.source, path, false),
        );
        error.hint = Some("add it to Project.spec.domains".into());
        self.errors.push(error);
    }
    fn extension_type(&mut self, resource: &Resource, value: &Value, path: &str, expected: &str) {
        self.reference(resource, "Extension", value, path, false);
        let Some(name) = value.as_str() else { return };
        let Some(target) = self.targets.get(&("Extension", name)) else {
            return;
        };
        // Fragments may omit type until merge; do not invent a type/default.
        let Some(actual) = target.spec.get("type").and_then(Value::as_str) else {
            return;
        };
        if actual != expected {
            self.errors.push(Diagnostic::new("PLG-4003", &resource.file, path,
                format!("\"{name}\" referenced at {path} is a Extension/{actual}, expected Extension/{expected}"), position_at(&resource.source, path, false)));
        }
    }
}

/// Resolve the names explicitly present in every supplied project/pack resource.
/// This is not pack loading, merge, default expansion, or domain-overlap checking.
pub fn validate(resources: &[Resource]) -> Vec<Diagnostic> {
    validate_stage(resources, true)
}

/// C5 sees contributions before merge; only resolve declared names and kinds.
/// Template fields and instance constraints must wait for effective resources.
pub fn validate_contributions(resources: &[Resource]) -> Vec<Diagnostic> {
    validate_stage(resources, false)
}

fn validate_stage(resources: &[Resource], effective: bool) -> Vec<Diagnostic> {
    let mut checker = Checker {
        targets: catalog(resources),
        domains: domains(resources),
        errors: Vec::new(),
    };
    for resource in resources {
        let spec = &resource.spec;
        match resource.kind.as_str() {
            "Brief" if !effective => {
                checker.reference(resource, "Brief", &spec["from"], "spec.from", false);
            }
            "Blueprint" => {
                for (field, kind) in [("policy", "Policy"), ("shield", "Shield")] {
                    checker.list(resource, kind, &spec[field], &format!("spec.{field}"));
                }
                for (field, kind) in [
                    ("check", "Check"),
                    ("budget", "Budget"),
                    ("egress", "Egress"),
                    ("knowledge", "Knowledge"),
                    ("cache", "Cache"),
                ] {
                    checker.reference(
                        resource,
                        kind,
                        &spec[field],
                        &format!("spec.{field}"),
                        false,
                    );
                }
                for field in ["delegate", "links.allow"] {
                    let value = if field == "delegate" {
                        &spec["delegate"]
                    } else {
                        &spec["links"]["allow"]
                    };
                    for (item, path) in items(value, &format!("spec.{field}")) {
                        checker.reference(
                            resource,
                            "Blueprint",
                            &item["to"],
                            &format!("{path}.to"),
                            false,
                        );
                        if field == "delegate"
                            && item["to"].as_str() == Some(resource.name.as_str())
                        {
                            checker.errors.push(Diagnostic::new(
                                "PLG-3107",
                                &resource.file,
                                format!("{path}.to"),
                                "delegate target must not refer to itself",
                                position_at(&resource.source, &format!("{path}.to"), false),
                            ));
                        }
                    }
                }
                if let Some(secrets) = spec["secrets"].as_object() {
                    for name in secrets.keys() {
                        checker.reference(
                            resource,
                            "Connector",
                            &Value::String(name.clone()),
                            &format!("spec.secrets.{name}"),
                            true,
                        );
                    }
                }
                for (value, path) in items(&spec["domains"], "spec.domains") {
                    checker.domain(resource, value, &path);
                }
            }
            "Policy" | "Check" => {
                for (value, path) in items(&spec["extensions"], "spec.extensions") {
                    checker.extension_type(
                        resource,
                        value,
                        &path,
                        if resource.kind == "Policy" {
                            "rule"
                        } else {
                            "check"
                        },
                    );
                }
            }
            "Routes" => {
                if let Some(tasks) = spec["intent"]["task_types"].as_object() {
                    for (task, value) in tasks {
                        checker.reference(
                            resource,
                            "Blueprint",
                            value,
                            &format!("spec.intent.task_types.{task}"),
                            false,
                        );
                    }
                }
                for (item, path) in items(&spec["intent"]["keywords"], "spec.intent.keywords") {
                    checker.reference(
                        resource,
                        "Blueprint",
                        &item["blueprint"],
                        &format!("{path}.blueprint"),
                        false,
                    );
                }
                checker.list(
                    resource,
                    "Blueprint",
                    &spec["intent"]["classify"]["choices"],
                    "spec.intent.classify.choices",
                );
            }
            "Project" => {
                checker.domain(resource, &spec["default_domain"], "spec.default_domain");
                if let Some(backends) = spec["backends"].as_object() {
                    for (name, backend) in backends {
                        checker.extension_type(
                            resource,
                            &backend["extension"],
                            &format!("spec.backends.{name}.extension"),
                            match name.as_str() {
                                "scanner" => "scanner",
                                "classifier" => "classifier",
                                _ => "backend",
                            },
                        );
                    }
                }
            }
            "Connector" => checker.extension_type(
                resource,
                &spec["server"]["extension"],
                "spec.server.extension",
                "connector",
            ),
            "Watch" => {
                for (item, path) in items(&spec["alarms"], "spec.alarms") {
                    checker.reference(
                        resource,
                        "Blueprint",
                        &item["blueprint"],
                        &format!("{path}.blueprint"),
                        false,
                    );
                    checker.domain(resource, &item["domain"], &format!("{path}.domain"));
                }
            }
            "Operations" => {
                for (item, path) in items(&spec["dispatch"]["policies"], "spec.dispatch.policies") {
                    checker.reference(
                        resource,
                        "Blueprint",
                        &item["blueprint"],
                        &format!("{path}.blueprint"),
                        false,
                    );
                }
            }
            _ => (),
        }
    }
    if effective {
        checker
            .errors
            .extend(crate::brief::validate_instances(resources));
    }
    checker.errors
}

/// Validate the compile selector without restricting the returned resource set.
/// FEP request decoding/calling this helper belongs to the protocol component.
pub fn validate_selector_domain(resources: &[Resource], domain: &str) -> Option<Diagnostic> {
    if domains(resources).contains(domain) {
        return None;
    }
    let position = resources
        .iter()
        .find(|r| r.kind == "Project")
        .map(|r| r.position)
        .unwrap_or(iac_syntax::Position {
            line: 1,
            column: 1,
            offset: 0,
        });
    let mut error = Diagnostic::new(
        "PLG-4004",
        "<selector>",
        "selector.domain",
        format!("domain \"{domain}\" referenced at selector.domain is not declared"),
        position,
    );
    error.hint = Some("add it to Project.spec.domains".into());
    Some(error)
}
