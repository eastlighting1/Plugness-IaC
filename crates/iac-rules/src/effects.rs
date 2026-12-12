//! Table6.2 effects; mutation primitives retain provenance and enforce conflicts.
use crate::{Context, Rule, fail};
use iac_merge::kernel::MergeError;
use serde_json::{Value, json};

pub(crate) const BRIEF_TEMPLATE: &str = "Task {{task_id}}: {{goal}}\nBase commit: {{base_commit}}\nDone criteria:\n{{#each done_criteria}}- {{this}}\n{{/each}}\n";
fn at<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().try_fold(value, |v, key| v.get(*key))
}
fn named(ctx: &Context, rule: &Rule, kind: &str, name: &str, path: &str) -> Result<(), MergeError> {
    if ctx.resources.contains_key(&(kind.into(), name.into())) {
        Ok(())
    } else {
        Err(fail(
            rule,
            "PLG-4001",
            path,
            format!("{kind} \"{name}\" does not exist"),
        ))
    }
}
fn text<'a>(value: &'a Value, rule: &Rule, path: &str) -> Result<&'a str, MergeError> {
    value
        .as_str()
        .ok_or_else(|| fail(rule, "PLG-3106", path, "expected string"))
}
fn list<'a>(value: &'a Value, rule: &Rule, path: &str) -> Result<&'a [Value], MergeError> {
    value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| fail(rule, "PLG-3106", path, "expected list"))
}
fn normalize(
    rule: &Rule,
    kind: &str,
    name: &str,
    spec: Value,
    path: &str,
) -> Result<Value, MergeError> {
    let parsed = iac_syntax::parse(spec.to_string().as_bytes());
    if let Some(error) = parsed.diagnostics.first() {
        return Err(fail(rule, error.code, path, &error.message));
    }
    iac_model::contribution::validate_contribution(
        kind,
        name,
        &parsed.documents[0],
        &rule.source.file,
    )
    .map_err(|errors| fail(rule, errors[0].code, path, &errors[0].message))
}
fn policy(
    ctx: &mut Context,
    rule: &Rule,
    rules: Vec<Value>,
    deny: bool,
    path: &str,
    source_indexes: Option<Vec<usize>>,
) -> Result<(), MergeError> {
    if rules.is_empty() {
        return Ok(());
    }
    let name = format!(
        "{}-rules-{}",
        rule.target,
        if deny { "deny" } else { "allow" }
    );
    // The generated resource's first ordinary contribution replaces an authored
    // rules array; later shorthand rules concatenate into that generated array.
    let first = ctx.generated_policies.insert(name.clone());
    ctx.generated(
        rule,
        "Policy",
        &name,
        if first {
            json!({"rules":[]})
        } else {
            json!({})
        },
        path,
    )?;
    let normalized = normalize(rule, "Policy", &name, json!({"rules":rules}), path)?;
    ctx.append_indexed(
        rule,
        "Policy",
        &name,
        "spec.rules",
        normalized["rules"].clone(),
        path,
        false,
        source_indexes.as_deref(),
    )?;
    ctx.ordered_attach(rule, &rule.target, &name, deny, path)
}

pub(crate) fn apply(ctx: &mut Context, rule: &Rule) -> Result<(), MergeError> {
    let bp = &rule.target;
    let apply = &rule.apply;
    if let Some(guard) = apply.get("guardrails") {
        for (surface, target) in [
            ("file_access", "fence.fs"),
            ("paths", "fence.paths"),
            ("network", "fence.net"),
            ("shell", "fence.shell"),
            ("web", "web"),
            ("egress", "egress"),
        ] {
            if let Some(value) = guard.get(surface) {
                ctx.set(
                    rule,
                    "Blueprint",
                    bp,
                    &format!("spec.{target}"),
                    value.clone(),
                    &format!("guardrails.{surface}"),
                )?;
            }
        }
        if guard.get("file_access").and_then(Value::as_str) == Some("read_only") {
            let rules=plugness_types::parameters::defaults::WRITE_TOOLS.iter().map(|tool|json!({
                "id":format!("{}-deny-{}",rule.id,tool.to_lowercase()),"tool":tool,"decide":"deny",
                "reason":format!("Denied by rule {}: guardrails.file_access is read_only.",rule.id)
            })).collect();
            policy(ctx, rule, rules, true, "guardrails.file_access", None)?;
        }
        if let Some(enforcement) = guard.get("enforcement") {
            let level = match text(enforcement, rule, "guardrails.enforcement")? {
                "required" => "L2",
                other => other,
            };
            let fence = ["file_access", "paths", "shell"]
                .iter()
                .any(|key| guard.get(*key).is_some());
            let egress = ["network", "web", "egress"]
                .iter()
                .any(|key| guard.get(*key).is_some());
            if !fence && !egress {
                return Err(fail(
                    rule,
                    "PLG-3114",
                    "guardrails.enforcement",
                    "enforcement needs a guardrail key",
                ));
            }
            if fence {
                ctx.max_level(
                    rule,
                    "Blueprint",
                    bp,
                    "spec.requires.fence",
                    level,
                    "guardrails.enforcement",
                )?;
            }
            if egress {
                ctx.max_level(
                    rule,
                    "Blueprint",
                    bp,
                    "spec.requires.egress",
                    level,
                    "guardrails.enforcement",
                )?;
            }
        }
    }
    // Select an explicit Check first when this same rule also adds required fields.
    for (group, kind) in [("check", "Check"), ("budget", "Budget")] {
        if let Some(value) = at(apply, &[group, "reference"]) {
            let name = text(value, rule, &format!("{group}.reference"))?;
            ctx.reference(rule, kind, name, &format!("{group}.reference"));
            ctx.set(
                rule,
                "Blueprint",
                bp,
                &format!("spec.{group}"),
                value.clone(),
                &format!("{group}.reference"),
            )?;
        }
    }
    if let Some(context) = apply.get("context") {
        let supplied = context
            .get("brief")
            .map(|v| text(v, rule, "context.brief"))
            .transpose()?;
        let name = supplied
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{bp}-brief"));
        if supplied.is_some() {
            named(ctx, rule, "Brief", &name, "context.brief")?;
            if ctx.get("Brief", &name, "spec.template").is_none()
                || ctx.get("Brief", &name, "spec.from").is_some()
            {
                return Err(fail(
                    rule,
                    "PLG-4003",
                    "context.brief",
                    format!("Brief \"{name}\" is not a template"),
                ));
            }
        }
        if let Some(references) = context.get("references") {
            for value in list(references, rule, "context.references")? {
                if !text(value, rule, "context.references")?.starts_with("file://") {
                    return Err(fail(
                        rule,
                        "PLG-3107",
                        "context.references",
                        "expected file:// reference",
                    ));
                }
            }
            if supplied.is_none() {
                if ctx.get("Brief", &name, "spec.from").is_some() {
                    return Err(fail(
                        rule,
                        "PLG-4003",
                        "context.references",
                        format!("Brief \"{name}\" is not a template"),
                    ));
                }
                // RUL15 ordinary generated overlay: the normative scalar replaces
                // a same-name authored template; the references operation is union.
                ctx.generated(
                    rule,
                    "Brief",
                    &name,
                    json!({"template":BRIEF_TEMPLATE}),
                    "context.references",
                )?;
            }
            ctx.union(
                rule,
                "Brief",
                &name,
                "spec.references",
                references.clone(),
                "context.references",
                None,
            )?;
        }
    }
    if let Some(value) = at(apply, &["tools", "references"]) {
        ctx.union(
            rule,
            "Blueprint",
            bp,
            "spec.tools",
            value.clone(),
            "tools.references",
            None,
        )?;
    }
    if let Some(required) = at(apply, &["output", "required_fields"]) {
        let fields = list(required, rule, "output.required_fields")?.to_vec();
        let existing = ctx
            .get("Blueprint", bp, "spec.check")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let name = existing.clone().unwrap_or_else(|| format!("{bp}-output"));
        if existing.is_some() {
            named(ctx, rule, "Check", &name, "output.required_fields")?;
        }
        if existing.is_none() || ctx.get("Check", &name, "spec.schema").is_none() {
            ctx.generated(
                rule,
                "Check",
                &name,
                json!({"schema":{"type":"object"}}),
                "output.required_fields",
            )?;
        }
        ctx.warn_shared(rule, "Check", &name, "check");
        ctx.union(
            rule,
            "Check",
            &name,
            "spec.schema.required",
            Value::Array(fields),
            "output.required_fields",
            None,
        )?;
        if existing.is_none() {
            ctx.set(
                rule,
                "Blueprint",
                bp,
                "spec.check",
                json!(name),
                "output.required_fields",
            )?;
        }
    }
    if let Some(value) = at(apply, &["policy", "rules"]) {
        let mut deny = Vec::new();
        let mut allow = Vec::new();
        let mut deny_indexes = Vec::new();
        let mut allow_indexes = Vec::new();
        for (index, item) in list(value, rule, "policy.rules")?.iter().enumerate() {
            match item.get("decide").and_then(Value::as_str) {
                Some("deny" | "ask") => {
                    deny.push(item.clone());
                    deny_indexes.push(index);
                }
                Some("allow") => {
                    allow.push(item.clone());
                    allow_indexes.push(index);
                }
                _ => {
                    return Err(fail(
                        rule,
                        "PLG-3107",
                        "policy.rules",
                        "PolicyRule decide must be deny, ask or allow",
                    ));
                }
            }
        }
        policy(ctx, rule, deny, true, "policy.rules", Some(deny_indexes))?;
        policy(ctx, rule, allow, false, "policy.rules", Some(allow_indexes))?;
    }
    if let Some(value) = at(apply, &["shield", "references"]) {
        for reference in list(value, rule, "shield.references")? {
            ctx.reference(
                rule,
                "Shield",
                text(reference, rule, "shield.references")?,
                "shield.references",
            );
        }
        ctx.union(
            rule,
            "Blueprint",
            bp,
            "spec.shield",
            value.clone(),
            "shield.references",
            None,
        )?;
    }
    for (keys, target, path) in [
        (
            &["shield", "input", "patterns"][..],
            "spec.input.patterns",
            "shield.input.patterns",
        ),
        (
            &["shield", "output", "pii", "patterns"][..],
            "spec.output.pii.patterns",
            "shield.output.pii.patterns",
        ),
    ] {
        if let Some(value) = at(apply, keys) {
            let name = format!("{bp}-rules");
            ctx.generated(rule, "Shield", &name, json!({}), path)?;
            let projection = if target == "spec.input.patterns" {
                json!({"input":{"patterns":value}})
            } else {
                json!({"output":{"pii":{"patterns":value}}})
            };
            let normalized = normalize(rule, "Shield", &name, projection, path)?;
            let patterns = at(&normalized, &keys[1..])
                .expect("validated projection")
                .clone();
            ctx.union(rule, "Shield", &name, target, patterns, path, Some("id"))?;
            ctx.union(
                rule,
                "Blueprint",
                bp,
                "spec.shield",
                json!([name]),
                path,
                None,
            )?;
        }
    }
    if let Some(value) = at(apply, &["watch", "alarms"]) {
        let names: Vec<_> = ctx
            .resources
            .keys()
            .filter(|(kind, _)| kind == "Watch")
            .map(|(_, name)| name.clone())
            .collect();
        if names.len() != 1 {
            return Err(fail(
                rule,
                "PLG-4001",
                "watch.alarms",
                "watch.alarms requires exactly one Watch",
            ));
        }
        let mut alarms = Vec::new();
        for value in list(value, rule, "watch.alarms")? {
            let mut alarm = value.clone();
            let object = alarm
                .as_object_mut()
                .ok_or_else(|| fail(rule, "PLG-3107", "watch.alarms", "alarm must be an object"))?;
            if object.contains_key("blueprint") {
                return Err(fail(
                    rule,
                    "PLG-3104",
                    "watch.alarms",
                    "blueprint is supplied by rule target",
                ));
            }
            object.insert("blueprint".into(), json!(bp));
            alarms.push(alarm);
        }
        let normalized = normalize(
            rule,
            "Watch",
            &names[0],
            json!({"alarms":alarms}),
            "watch.alarms",
        )?;
        ctx.union(
            rule,
            "Watch",
            &names[0],
            "spec.alarms",
            normalized["alarms"].clone(),
            "watch.alarms",
            Some("id"),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use iac_merge::{
        PendingRules,
        kernel::{Origin, Tracked},
    };
    use std::collections::BTreeMap;
    type Resources = BTreeMap<(String, String), Tracked>;
    fn tracked(value: Value) -> Tracked {
        Tracked {
            value,
            origins: BTreeMap::from([(
                "spec".into(),
                Origin {
                    layer: "pack".into(),
                    source: "plugness:pack/test@1".into(),
                    key_path: Some("spec".into()),
                    line: None,
                    column: None,
                },
            )]),
        }
    }
    fn resources() -> Resources {
        BTreeMap::from([(
            ("Blueprint".into(), "worker".into()),
            tracked(json!({"tools":["Read"],"instructions":"hi","requires":{"fence":"L3"}})),
        )])
    }
    fn pending(name: &str, rules: Value) -> PendingRules {
        let text=json!({"apiVersion":"plugness/v1alpha1","kind":"Blueprint","metadata":{"name":name},"spec":{"rules":rules}}).to_string();
        let parsed = iac_syntax::parse(text.as_bytes());
        assert!(parsed.is_valid(), "{:?}", parsed.diagnostics);
        PendingRules {
            source: iac_model::SourceDocument {
                file: format!(".plugness/blueprints/{name}.yaml"),
                node: parsed.documents.into_iter().next().unwrap(),
                layer: iac_model::Layer::Project,
            },
            rules,
        }
    }
    fn value<'a>(resources: &'a Resources, kind: &str, name: &str) -> &'a Value {
        &resources[&(kind.into(), name.into())].value
    }
    #[test]
    fn yf_rul_08_09_readonly_generated_tools_order_and_max_enforcement() {
        let result=crate::compile(&resources(),&[pending("worker",json!([{"id":"safe","when":"before_tool","apply":{"guardrails":{"file_access":"read_only","network":"off","enforcement":"required"}}}]))]).unwrap();
        let bp = value(&result.resources, "Blueprint", "worker");
        assert_eq!(bp["fence"]["fs"], "read_only");
        assert_eq!(bp["requires"]["fence"], "L3");
        assert_eq!(bp["requires"]["egress"], "L2");
        assert_eq!(bp["policy"], json!(["worker-rules-deny"]));
        let rules = value(&result.resources, "Policy", "worker-rules-deny")["rules"]
            .as_array()
            .unwrap();
        assert_eq!(rules.len(), 5);
        for (entry, tool) in rules
            .iter()
            .zip(plugness_types::parameters::defaults::WRITE_TOOLS)
        {
            assert_eq!(entry["tool"], *tool);
            assert_eq!(entry["id"], format!("safe-deny-{}", tool.to_lowercase()));
            assert_eq!(entry["decide"], "deny");
            assert_eq!(
                entry["reason"],
                "Denied by rule safe: guardrails.file_access is read_only."
            );
        }
    }
    #[test]
    fn yf_rul_10_11_12_generated_brief_tools_and_output() {
        let result=crate::compile(&resources(),&[pending("worker",json!([{"id":"prepare","when":"before_assignment","apply":{"context":{"references":["file://docs/a.md","file://docs/a.md"]},"tools":{"references":["Read","Gr*"]},"output":{"required_fields":["z","a","z"]}}}]))]).unwrap();
        let bp = value(&result.resources, "Blueprint", "worker");
        assert!(bp["tools"].as_array().unwrap().contains(&json!("Gr*")));
        assert_eq!(bp["check"], "worker-output");
        assert_eq!(
            value(&result.resources, "Brief", "worker-brief")["template"],
            BRIEF_TEMPLATE
        );
        assert_eq!(
            value(&result.resources, "Brief", "worker-brief")["references"],
            json!(["file://docs/a.md"])
        );
        assert_eq!(
            value(&result.resources, "Check", "worker-output")["schema"],
            json!({"type":"object","required":["a","z"]})
        );
        assert!(bp.get("on_unavailable").is_none());
    }
    #[test]
    fn yf_rul_12_shared_check_warning_and_same_rule_reference_selection() {
        let mut r = resources();
        r.insert(("Check".into(),"report".into()),tracked(json!({"schema":{"type":"object","properties":{"old":{"type":"string"}},"required":["old"]}})));
        r.insert(
            ("Blueprint".into(), "other".into()),
            tracked(json!({"tools":["Read"],"instructions":"hi","check":"report"})),
        );
        let result=crate::compile(&r,&[pending("worker",json!([{"id":"report","when":"on_complete","apply":{"check":{"reference":"report"},"output":{"required_fields":["new"]}}}]))]).unwrap();
        assert_eq!(
            value(&result.resources, "Check", "report")["schema"]["required"],
            json!(["new", "old"])
        );
        assert!(
            value(&result.resources, "Check", "report")["schema"]["properties"]
                .get("old")
                .is_some()
        );
        assert_eq!(result.warnings.len(), 1);
        assert_eq!(result.warnings[0].code, "PLG-5004");
        assert!(result.warnings[0].message.contains("other"));
    }
    #[test]
    fn yf_rul_14_policy_partition_order_and_surface_condition_expansion() {
        let mut r = resources();
        r.get_mut(&("Blueprint".into(), "worker".into()))
            .unwrap()
            .value["policy"] = json!(["existing"]);
        let result=crate::compile(&r,&[pending("worker",json!([{"id":"z","when":"before_tool","apply":{"policy":{"rules":[{"id":"z-deny","tool":"Write","decide":"deny"},{"id":"z-allow","tool":"Read","decide":"allow"}]}}},{"id":"a","when":"before_tool","apply":{"policy":{"rules":[{"id":"a-ask","tool":"Bash","decide":"ask","match":{"argv":["git","status"],"path":{"glob":"src/**"}}}]}}}]))]).unwrap();
        assert_eq!(
            value(&result.resources, "Blueprint", "worker")["policy"],
            json!(["worker-rules-deny", "existing", "worker-rules-allow"])
        );
        let rules = &value(&result.resources, "Policy", "worker-rules-deny")["rules"];
        assert_eq!(rules[0]["id"], "a-ask");
        assert_eq!(rules[1]["id"], "z-deny");
        assert!(rules[0]["match"]["all"].is_array());
    }
    #[test]
    fn yf_rul_14_shield_budget_watch_and_unavailable() {
        let mut r = resources();
        r.insert(("Budget".into(), "small".into()), tracked(json!({})));
        r.insert(("Watch".into(), "watch".into()), tracked(json!({})));
        r.insert(("Shield".into(), "existing".into()), tracked(json!({})));
        let result=crate::compile(&r,&[pending("worker",json!([
            {"id":"budget","when":"before_turn","apply":{"budget":{"reference":"small"}},"on_unavailable":"warn"},
            {"id":"input","when":"on_input","apply":{"shield":{"references":["existing"],"input":{"patterns":[{"id":"secret","regex":"secret","action":"block"}]}}}},
            {"id":"output","when":"after_tool","apply":{"shield":{"output":{"pii":{"patterns":[{"id":"key","regex":"key","label":"key"}]}}}}},
            {"id":"watch","when":"on_period","apply":{"watch":{"alarms":[{"id":"slow","domain":"default","metric":"decision_latency_ms","op":"gt","threshold":10,"window":"1m"}]}}}
        ]))]).unwrap();
        let bp = value(&result.resources, "Blueprint", "worker");
        assert_eq!(bp["budget"], "small");
        assert!(
            !bp["shield"]
                .as_array()
                .unwrap()
                .contains(&json!("shield-basic")),
            "rule union does not introduce absent defaults"
        );
        assert_eq!(bp["on_unavailable"], "warn");
        assert!(
            bp["shield"]
                .as_array()
                .unwrap()
                .contains(&json!("worker-rules"))
        );
        assert_eq!(
            value(&result.resources, "Shield", "worker-rules")["input"]["patterns"][0]["id"],
            "secret"
        );
        assert_eq!(
            value(&result.resources, "Shield", "worker-rules")["output"]["pii"]["patterns"][0]["id"],
            "key"
        );
        assert_eq!(
            value(&result.resources, "Watch", "watch")["alarms"][0]["blueprint"],
            "worker"
        );
    }
    #[test]
    fn yf_rul_10_14_15_named_types_watch_cardinality_and_name_bounds() {
        let mut r = resources();
        r.insert(
            ("Brief".into(), "instance".into()),
            tracked(json!({"from":"template"})),
        );
        assert_eq!(crate::compile(&r,&[pending("worker",json!([{"id":"brief","when":"before_assignment","apply":{"context":{"brief":"instance","references":["file://a"]}}}]))]).unwrap_err().code,"PLG-4003");
        assert_eq!(
            crate::compile(
                &r,
                &[pending(
                    "worker",
                    json!([{"id":"watch","when":"on_period","apply":{"watch":{"alarms":[]}}}])
                )]
            )
            .unwrap_err()
            .code,
            "PLG-4001"
        );
        let name = "a".repeat(60);
        let mut r = Resources::new();
        r.insert(
            ("Blueprint".into(), name.clone()),
            tracked(json!({"instructions":"hi","tools":["Read"]})),
        );
        assert_eq!(crate::compile(&r,&[pending(&name,json!([{"id":"read","when":"before_tool","apply":{"guardrails":{"file_access":"read_only"}}}]))]).unwrap_err().code,"PLG-3108");
    }
    #[test]
    fn yf_rul_15_17_generated_collisions_use_ordinary_overlay_and_keep_source_indices() {
        let mut r = resources();
        r.insert(
            ("Brief".into(), "worker-brief".into()),
            tracked(json!({"template":"Custom {{goal}}","references":["file://existing.md"]})),
        );
        r.insert(("Check".into(),"worker-output".into()),tracked(json!({"schema":{"type":"object","properties":{"existing":{"type":"string"}},"required":["existing"]}})));
        r.insert(
            ("Policy".into(), "worker-rules-deny".into()),
            tracked(json!({"rules":[{"id":"existing","tool":"Write","decide":"allow"}]})),
        );
        let mut explicitly_named = r.clone();
        explicitly_named
            .get_mut(&("Blueprint".into(), "worker".into()))
            .unwrap()
            .value["check"] = json!("worker-output");
        let named_result=crate::compile(&explicitly_named,&[pending("worker",json!([{"id":"named","when":"before_assignment","apply":{"context":{"brief":"worker-brief","references":["file://added.md"]},"output":{"required_fields":["added"]}}}]))]).unwrap();
        assert_eq!(
            value(&named_result.resources, "Brief", "worker-brief")["template"],
            "Custom {{goal}}"
        );
        assert!(
            value(&named_result.resources, "Check", "worker-output")["schema"]["properties"]
                .get("existing")
                .is_some()
        );
        assert_eq!(
            value(&named_result.resources, "Check", "worker-output")["schema"]["required"],
            json!(["added", "existing"])
        );
        let result=crate::compile(&r,&[pending("worker",json!([
            {"id":"a","when":"before_assignment","apply":{"context":{"references":["file://added.md"]},"output":{"required_fields":["added"]}}},
            {"id":"b","when":"before_tool","apply":{"policy":{"rules":[{"id":"permit","tool":"Read","decide":"allow"},{"id":"refuse","tool":"Write","decide":"deny"}]}}},
            {"id":"c","when":"on_complete","apply":{"output":{"required_fields":["second"]}}}
        ]))]).unwrap();
        assert_eq!(
            value(&result.resources, "Brief", "worker-brief")["template"],
            BRIEF_TEMPLATE
        );
        assert_eq!(
            value(&result.resources, "Brief", "worker-brief")["references"],
            json!(["file://existing.md", "file://added.md"])
        );
        assert_eq!(
            value(&result.resources, "Check", "worker-output")["schema"]["required"],
            json!(["added", "second"])
        );
        assert!(
            value(&result.resources, "Check", "worker-output")["schema"]["properties"]
                .get("existing")
                .is_none()
        );
        let policy = &result.resources[&("Policy".into(), "worker-rules-deny".into())];
        assert_eq!(policy.value["rules"].as_array().unwrap().len(), 1);
        assert_eq!(policy.value["rules"][0]["id"], "refuse");
        assert_eq!(
            policy.origins["spec.rules[0]"].key_path.as_deref(),
            Some("rules[1].apply.policy.rules[1]")
        );
    }
}
