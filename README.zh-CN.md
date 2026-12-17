# Plugness YAML 前端 (`plugness-iac`)

> 语言: [English](README.md) | [한국어](README.ko.md) | **简体中文**

`plugness-iac` 是 Plugness 的 Terraform 风格 Strict YAML 配置前端（`plugness-frontend-yaml`）。它负责解析项目本地的 YAML 资源，处理内置 Pack 与分层覆盖，展开 `rules:` 简写与 Brief 模板，并输出供 `plugness` 核心消费的统一规范中间表示（IR）。

```mermaid
flowchart LR
  Y["YAML 文件"] --> P["Strict 解析器"]
  P --> M["Pack 与分层合并"]
  M --> R["规则展开"]
  R --> IR["规范 IR"]
```

## 核心能力

Strict YAML 为团队提供可审计、无隐式行为的配置边界。锚点（`&`）、别名（`*`）、合并键（`<<`）、自定义标签、重复键、双向（bidi）控制字符以及跳出项目根目录的符号链接或联接点都会在解析阶段直接拒绝，同时强制限制文件大小、节点数、嵌套深度与解析预算（fuel）。

配置按固定顺序分层合并：内置 Pack（`use:`）、项目默认值、Blueprint 覆盖、显式 `$append`/`$prepend` 列表编辑，以及 `--set` 命令行覆盖，并保留逐字段的来源溯源（provenance）。前端内置 6 个版本化 Pack、7 个初始预设、`rules:` 简写展开、保留注释的无损格式化器（`fmt`）、本地编辑器 JSON Schema 导出（`schema`），以及带重编译校验的 IR 导出（`export`）。

YAML 与本体两个前端编译为完全相同的 15 种资源和一致的快照 ID，项目可在 `plugness-iac` 与 `plugness-onto` 之间无损转换。

## 快速开始

Windows x64 环境需要 Python 3.11+ 或 Node.js 20+，任选一种方式安装：

`uv add "plugness-core[iac]"` · `npm i plugness-core plugness-iac`

若需转换为 Turtle 格式，需要同时安装两个前端，请运行 `uv add plugness` 或 `npm i plugness`。项目本地安装后，请使用 `uv run plugness` 或 `npx plugness` 执行以下命令。

```sh
# 使用预设初始化 YAML 项目
plugness init --frontend yaml --preset readonly
plugness pack lock
plugness validate

# 导出编辑器 Schema 并检查格式
plugness schema export
plugness fmt --yes
plugness fmt --check

# 冻结为内容寻址 Golden Image 或转换为本体项目
plugness freeze
plugness convert --to onto --out ontology-copy
```

## 文档

建议从 [用户指南（层级 0–3）](docs/zh-CN/guide.md)（[English](docs/en/guide.md) | [한국어](docs/ko/guide.md)）入手，依次体验预设初始化、策略配置、运维资源与双向转换。如需了解解析限制与分层优先级，请参阅 [Strict YAML 语法与合并](docs/zh-CN/syntax-and-merge.md)（[English](docs/en/syntax-and-merge.md) | [한국어](docs/ko/syntax-and-merge.md)）；如需查阅内置基线，请参阅 [内置 Pack 与预设](docs/zh-CN/packs-and-presets.md)（[English](docs/en/packs-and-presets.md) | [한국어](docs/ko/packs-and-presets.md)）。

补充参考：[语法语料库 README](plugness-iac/corpus/syntax/README.md)。

## FEP 能力与内置资产

`plugness-iac` 实现了必选 FEP 方法（`handshake`、`detect`、`compile`）以及可选的编写与检查方法（`init`、`packs.list`、`packs.show`、`packs.eject`、`fmt`、`migrate`、`schema`、`explain`、`export`）。所有涉及文件变更的方法只返回文件计划，路径边界检查、备份与确认写入统一由 `plugness` 核心执行。

内置资产包含 6 个 Pack（`plugness-iac/packs/`）、7 个初始预设（`plugness-iac/presets/`）、YAML 编写 Schema（`spec/yaml/`）、语法与非法输入语料（`plugness-iac/corpus/`），以及共享一致性场景（`conformance/yaml/`）。

## 构建与测试

前端 crate（`iac-syntax`、`iac-loader`、`iac-model`、`iac-packs`、`iac-merge`、`iac-rules`、`iac-tools`、`iac-diagnostics`、`iac-protocol`）位于 `crates/` 目录，通过根 Cargo workspace（Rust 1.85+，edition 2024）构建：

```sh
python assemble.py
cargo test --release --locked --workspace --lib
```

运行确定性变异 Fuzz 测试：

```powershell
# Windows
pwsh -File plugness-iac/tools/fuzz.ps1 -Seconds 600
```

```sh
# Linux
sh plugness-iac/tools/fuzz-linux.sh 600
```
