//! Pure rules shorthand compiler, connected to merge stage4c.
mod effects;
mod engine;
pub use engine::{Compilation, Resources, Warning, compile};
pub(crate) use engine::{Context, Rule, fail};
#[derive(Clone, Copy, Debug, Default)]
pub struct Compiler;
impl iac_merge::RuleCompiler for Compiler {
    fn compile_stage(
        &self,
        resources: &Resources,
        pending: &[iac_merge::PendingRules],
    ) -> Result<iac_merge::RuleStage, iac_merge::kernel::MergeError> {
        let compiled = compile(resources, pending)?;
        Ok(iac_merge::RuleStage {
            resources: compiled.resources,
            warnings: compiled.warnings,
        })
    }
}
