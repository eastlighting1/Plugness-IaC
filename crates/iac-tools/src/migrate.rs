//! Pure, ordered migration registry. This release has no historical versions.
pub struct Step {
    pub from: &'static str,
    pub to: &'static str,
    pub summary: &'static str,
    pub transform: fn(&str) -> Result<String, String>,
}
pub struct Registry {
    pub versions: &'static [&'static str],
    pub steps: Vec<Step>,
}
pub struct Migration {
    pub content: String,
    pub summaries: Vec<&'static str>,
}
impl Registry {
    pub fn plan(&self, source: &str, target: &str, content: &str) -> Result<Migration, String> {
        if !self.versions.contains(&target) {
            return Err("unknown_target".into());
        }
        if !self.versions.contains(&source) {
            return Err("unsupported_source".into());
        }
        let mut version = source;
        let mut content = content.to_owned();
        let mut summaries = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        while version != target {
            if !seen.insert(version) {
                return Err("migration_cycle".into());
            }
            let step = self
                .steps
                .iter()
                .find(|s| s.from == version)
                .ok_or("no_migration_path")?;
            content = (step.transform)(&content)?;
            summaries.push(step.summary);
            version = step.to;
        }
        Ok(Migration { content, summaries })
    }
}
pub fn release() -> Registry {
    Registry {
        versions: &[iac_model::API_VERSION],
        steps: vec![],
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chained_steps_execute_in_order() {
        let r = Registry {
            versions: &["a", "b", "c"],
            steps: vec![
                Step {
                    from: "a",
                    to: "b",
                    summary: "a to b",
                    transform: |s| Ok(s.replace("version: a", "version: b")),
                },
                Step {
                    from: "b",
                    to: "c",
                    summary: "b to c",
                    transform: |s| Ok(s.replace("version: b", "version: c")),
                },
            ],
        };
        let m = r.plan("a", "c", "version: a\nvalue: 3\n").unwrap();
        assert_eq!(m.content, "version: c\nvalue: 3\n");
        assert_eq!(m.summaries, ["a to b", "b to c"]);
        assert!(r.plan("a", "bad", "").is_err());
    }
    #[test]
    fn current_release_is_byte_preserving() {
        let s = "# comment\napiVersion: plugness/v1alpha1\n";
        let m = release()
            .plan(iac_model::API_VERSION, iac_model::API_VERSION, s)
            .unwrap();
        assert_eq!(m.content, s);
        assert!(m.summaries.is_empty());
    }
}
