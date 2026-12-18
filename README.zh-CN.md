<h1 align="center">Plugness IaC</h1>

<p align="center">
  <strong>Plugness 的严格 YAML 配置前端，支持可复用的配置包、预设和分层覆盖</strong>
</p>

<p align="center">
  <a href="https://pypi.org/project/plugness-iac/"><img src="https://img.shields.io/pypi/v/plugness-iac" alt="PyPI version"></a>
  <a href="https://www.npmjs.com/package/plugness-iac"><img src="https://img.shields.io/npm/v/plugness-iac" alt="npm version"></a>
  <img src="https://img.shields.io/badge/status-alpha-D97706" alt="Alpha">
  <img src="https://img.shields.io/badge/engine-Rust-CE412B" alt="Rust">
  <img src="https://img.shields.io/badge/focus-Strict_YAML-0F766E" alt="Strict YAML">
  <a href="https://github.com/eastlighting1/Plugness-IaC/blob/main/LICENSE.md"><img src="https://img.shields.io/badge/license-MIT_OR_Apache--2.0-4B5563" alt="MIT OR Apache-2.0"></a>
</p>

<p align="center">
  <a href="https://github.com/eastlighting1/Plugness-IaC/actions/workflows/release.yml"><img src="https://github.com/eastlighting1/Plugness-IaC/actions/workflows/release.yml/badge.svg" alt="Test and release"></a>
</p>

<p align="center">
  <a href="#核心能力">核心能力</a> |
  <a href="#快速开始">快速开始</a> |
  <a href="#文档导航">文档导航</a> |
  <a href="#fep-能力与仓库资产">FEP 能力与仓库资产</a> |
  <a href="#构建与测试">构建与测试</a>
</p>

<p align="center">
  <a href="https://github.com/eastlighting1/Plugness-IaC/blob/main/README.md">English</a> · <a href="https://github.com/eastlighting1/Plugness-IaC/blob/main/README.ko.md">한국어</a> · <strong>简体中文</strong>
</p>

`plugness-iac` 是 Plugness 的 Terraform 风格 Strict YAML 配置前端（`plugness-frontend-yaml`）。它负责解析项目本地的 YAML 资源，处理内置 Pack 与分层覆盖，展开 `rules:` 简写与 Brief 模板，并输出供 `plugness` 核心消费的统一规范中间表示（IR）。

```mermaid
flowchart LR
  Y["YAML 文件"] --> P["Strict 解析器"]
  P --> M["Pack 与分层合并"]
  M --> R["规则展开"]
  R --> IR["规范 IR"]
```

YAML 与本体两个前端编译为完全相同的 15 种资源和一致的快照 ID，项目可在 `plugness-iac` 与 `plugness-onto` 之间无损转换。

## 核心能力

Strict YAML 为团队提供确定性、可审计、无隐式行为的配置边界：

- **严格解析安全**：直接拒绝锚点、别名、合并键、自定义标签、重复键、双向控制字符以及跳出项目根目录的符号链接或联接点，并强制限制文件大小、节点数、嵌套深度与解析预算。
- **确定性分层合并**：按固定顺序合并内置 Pack、项目默认值、Blueprint 覆盖、显式 `$append`/`$prepend` 列表编辑与 `--set` 命令行覆盖，并保留逐字段的来源溯源。
- **编写与校验工具链**：内置 6 个版本化 Pack、7 个初始预设、`rules:` 简写展开、保留注释的无损格式化器（`fmt`）、本地编辑器 JSON Schema 导出（`schema`）以及带重编译校验的 IR 导出（`export`）。

## 快速开始

预构建包适用于 **Windows x64** 环境的 **Python 3.11+** 或 **Node.js 20+**。请按需选择安装方式：

| 使用场景 | Python | Node.js |
| --- | --- | --- |
| YAML + JSON IR | `uv add "plugness-core[iac]"` | `npm i plugness-core plugness-iac` |
| YAML + Turtle + JSON IR（支持双向转换） | `uv add plugness` | `npm i plugness` |

项目本地安装后，请在以下命令前加上 `uv run` 或 `npx`：

```sh
# 1. 使用预设初始化 YAML 项目并锁定 Pack 哈希
plugness init --frontend yaml --preset readonly
plugness pack lock
plugness validate

# 2. 导出本地编辑器 Schema 并检查格式
plugness schema export
plugness fmt --yes
plugness fmt --check

# 3. 冻结为内容寻址 Golden Image 或转换为本体项目
plugness freeze
plugness convert --to onto --out ontology-copy
```

## 文档导航

建议先通过用户指南上手完整流程，再按需查阅语法与内置基线文档：

- [用户指南（层级 0–3）](docs/zh-CN/guide.md)：涵盖预设初始化、策略配置、运维资源、Connector 与双向转换。
- [Strict YAML 语法与合并](docs/zh-CN/syntax-and-merge.md)：介绍解析限制、文件发现、分层优先级与 `rules:` 简写展开。
- [内置 Pack 与预设](docs/zh-CN/packs-and-presets.md)：对比 6 个版本化 Pack 与 7 个初始预设的职责与场景。
- [语法语料库 README](plugness-iac/corpus/syntax/README.md)：合法与非法 YAML 语法测试用例说明。

## FEP 能力与仓库资产

`plugness-iac` 通过前端执行协议（FEP）与 `plugness` 核心交互。所有涉及文件变更的 FEP 方法只返回文件计划，路径边界检查、备份与确认写入统一由核心执行。

- **FEP 方法**
  - 必选方法：`handshake`、`detect`、`compile`
  - 可选编写与检查方法：`init`、`packs.list`、`packs.show`、`packs.eject`、`fmt`、`migrate`、`schema`、`explain`、`export`
- **内置资产**
  - `plugness-iac/packs/`：6 个版本化基线 Pack
  - `plugness-iac/presets/`：7 个初始项目预设
  - `spec/yaml/`：YAML 编写用 JSON Schema
  - `plugness-iac/corpus/`：语法与非法输入语料
  - `conformance/yaml/`：共享一致性测试场景
- **前端 crate（`crates/`）**
  - `iac-syntax`、`iac-loader`、`iac-model`：Strict YAML 解析、文件发现与模型类型
  - `iac-packs`、`iac-merge`、`iac-rules`：Pack 解析、分层合并与 `rules:` 简写展开
  - `iac-tools`、`iac-diagnostics`、`iac-protocol`：格式化/Schema/导出工具、诊断信息与 FEP 协议

## 构建与测试

从根 Cargo workspace 构建与测试需使用 Rust 1.85+（edition 2024）：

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
