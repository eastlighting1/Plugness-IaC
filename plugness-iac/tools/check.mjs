import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
const cwd = fileURLToPath(new URL('../', import.meta.url));
// cwd has no Cargo.toml since the single workspace: select the YAML frontend crates explicitly.
const iac = ['iac-syntax', 'iac-loader', 'iac-model', 'iac-packs', 'iac-merge', 'iac-rules', 'iac-tools', 'iac-diagnostics', 'iac-protocol'].flatMap(name => ['-p', name]);
const env = { ...process.env, CARGO_INCREMENTAL: '0', CARGO_BUILD_JOBS: '1', CARGO_PROFILE_DEV_DEBUG: '0', CARGO_PROFILE_TEST_DEBUG: '0' };
for (const [command, args] of [
  ['node', ['tools/check-trace.mjs']],
  ['node', ['tools/check-loader-trace.mjs']],
  ['node', ['tools/check-model-trace.mjs']],
  ['node', ['tools/check-packs-trace.mjs']],
  ['node', ['tools/check-merge-trace.mjs']],
  ['node', ['tools/check-rules-trace.mjs']],
  ['node', ['tools/check-brief-trace.mjs']],
  ['node', ['tools/check-m1-trace.mjs']],
  ['node', ['tools/check-frontend-security.mjs']],
  ['node', ['tools/check-pack-changes.mjs', '--self-test']],
  ['node', ['tools/check-pack-changes.mjs']],
  ['cargo', ['fmt', ...iac, '--', '--check']],
  ['cargo', ['test', '--offline', '--locked', ...iac]],
  ['cargo', ['clippy', '--offline', '--locked', ...iac, '--all-targets', '--', '-D', 'warnings']],
]) {
  const result = spawnSync(command, args, { cwd, env, stdio: 'inherit' });
  if (result.error) throw result.error;
  if (result.status !== 0) process.exit(result.status ?? 1);
}






