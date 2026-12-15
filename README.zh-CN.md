# Plugness YAML 前端 (`plugness-iac`)

> 语言: [English](README.md) | [한국어](README.ko.md) | **简体中文**

**`plugness-iac`** 是 Plugness 的 Terraform 风格 Strict YAML 配置前端（`plugness-frontend-yaml`）。它解析项目本地的 YAML 资源，处理内置 Pack 与分层合并，展开 `rules:` 简写与 Brief 模板，并输出供 `plugness` 核心消费的统一规范中间表示（IR）。

## 核心特性

- **Strict YAML 安全边界**：拒绝锚点（`&`）、别名（`*`）、合并键（`<<`）、自定义标签、重复键、双向（bidi）控制字符以及跳出项目根目录的符号链接/联接点，并强制执行文件大小、节点数、嵌套深度与预算（fuel）上限。
- **确定性分层合并**：按固定顺序合并内置 Pack（`use:`）、项目默认值、Blueprint 覆盖、显式 `$append`/`$prepend` 列表操作符与 `--set` 参数，同时保留逐字段来源溯源（provenance）。
- **便捷编写体验**：内置 6 个版本化 Pack、7 个初始预设、`rules:` 简写展开、无损 CST 格式化器（`fmt`）、编辑器 JSON Schema 导出（`schema`）以及经校验的 IR 双向转换（`export`）。
- **与本体前端完全等价的 IR**：面向相同的 15 种资源并生成与 `plugness-onto` 完全一致的快照 ID。

## 快速开始

Windows x64 需要 Python 3.11+ 或 Node.js 20+。请选择一种安装方式。

`uv add "plugness-core[iac]"` · `npm i plugness-core plugness-iac`

转换为 Turtle 需要两个前端，请使用 `uv add plugness` 或 `npm i plugness` 安装。

本地安装后，请使用 `uv run plugness` 或 `npx plugness` 运行以下命令。

```powershell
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

| 文档 | English | 한국어 | 简体中文 |
| --- | --- | --- | --- |
| 用户指南（层级 0–3） | [guide.md](docs/en/guide.md) | [guide.md](docs/ko/guide.md) | [guide.md](docs/zh-CN/guide.md) |
| Strict YAML 语法与合并 | [syntax-and-merge.md](docs/en/syntax-and-merge.md) | [syntax-and-merge.md](docs/ko/syntax-and-merge.md) | [syntax-and-merge.md](docs/zh-CN/syntax-and-merge.md) |
| 内置 Pack 与预设 | [packs-and-presets.md](docs/en/packs-and-presets.md) | [packs-and-presets.md](docs/ko/packs-and-presets.md) | [packs-and-presets.md](docs/zh-CN/packs-and-presets.md) |

兼容旧路径：[USER-GUIDE.md](USER-GUIDE.md) · [corpus/syntax/README.md](plugness-iac/corpus/syntax/README.md)。

## FEP 能力与内置资产

- **必选 FEP 方法**：`handshake`、`detect`、`compile`
- **可选 FEP 方法**：`init`、`packs.list`、`packs.show`、`packs.eject`、`fmt`、`migrate`、`schema`、`explain`、`export`
- **核心统一写盘**：所有文件变更类方法均只返回文件计划，由 `plugness` 核心执行路径边界检查、备份与确认写入。
- **内置资产**：6 个内置 Pack（`plugness-iac/packs/`）、7 个初始预设（`plugness-iac/presets/`）、YAML 编写 Schema（`spec/yaml/`）、语法与非法输入语料（`plugness-iac/corpus/`）以及共享一致性场景（`conformance/yaml/`）。

## 构建与测试

前端 crate（`iac-syntax`、`iac-loader`、`iac-model`、`iac-packs`、`iac-merge`、`iac-rules`、`iac-tools`、`iac-diagnostics`、`iac-protocol`）位于 `crates/`，通过根 Cargo workspace（Rust 1.85+ / edition 2024）构建：

```sh
python assemble.py
cargo test --release --locked --workspace --lib
```

确定性变异 Fuzz：

```powershell
# Windows
pwsh -File plugness-iac/tools/fuzz.ps1 -Seconds 600
```

```sh
# Linux
sh plugness-iac/tools/fuzz-linux.sh 600
```
