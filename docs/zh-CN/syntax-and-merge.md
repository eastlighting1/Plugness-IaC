# Strict YAML 语法、合并规则与 `rules:` 简写

> 语言: [English](../en/syntax-and-merge.md) | [한국어](../ko/syntax-and-merge.md) | **简体中文**

`plugness-iac` 将 YAML 1.2 限定为确定性、可审计的安全子集，防止配置借助隐式标签、锚点别名或文件系统逃逸隐藏行为。

```mermaid
flowchart LR
  D["发现文件"] --> P["Strict YAML 解析器"]
  P --> M["Pack 与分层合并"]
  M --> R["rules: 简写展开"]
  R --> S["CLI --set 覆盖"]
  S --> IR["规范 IR"]
```

## 1. Strict YAML 限制与上限

为防范 YAML 炸弹、隐式引用与歧义解析，解析器严格执行以下语法、数值与文件系统边界：

- **禁止的 YAML 语法**
  - 锚点（`&`）、别名（`*`）、合并键（`<<`）以及自定义标签（`!custom`）会以 `PLG-2xxx` 错误拒绝。
  - 重复映射键会以 `PLG-2001` 报错，并标出首次定义的行号。
  - 键、值与注释中的任意位置均禁止双向控制字符与非法 UTF-8。
- **数值与文件系统边界**
  - 十进制金额始终保留原始字面文本，绝不经由二进制浮点数转换。
  - 规模上限为单文件 1 MiB、项目总输入 16 MiB、最多 1,024 个文件与 2,048 个 IR 资源。
  - 跳出项目根目录的符号链接或联接点会被直接拒绝，`file://` 引用也仅限于项目根目录内且不执行环境变量插值。

## 2. 文件发现与 `include`

`plugness-iac` 从以下三个固定位置发现项目文件：

- **入口文件**：项目根目录的 `plugness.yaml`（`kind: Project`）。
- **类型目录**：13 个 `.plugness/<kind>/` 目录下的直接 `.yaml` 文件。类型目录中禁止子目录，违者报 `PLG-1007` 错误。
  - 核心与策略：`blueprints`、`briefs`、`policies`、`shields`、`checks`
  - 外部集成与数据：`connectors`、`egress`、`knowledge`、`caches`
  - 运维与观测：`budgets`、`routes`、`operations`、`watch`
- **显式包含**：`Project.spec.include` 非传递地加载指定文件或目录直接子级 `.yaml` 文件，适用于 `Extension` 声明或自定义团队目录。

## 3. 分层合并语义

各层按从低到高优先级依次折叠：

1. 内置 Pack（按 `spec.use` 声明顺序）
2. 项目默认值
3. 资源显式声明（如 `Blueprint`）
4. `rules:` 简写展开
5. CLI `--set` 覆盖（`--golden` 模式禁止）

合并过程中，各类值遵循固定规则：

- **标量**：后层直接替换前层值。
- **映射**：按键递归合并，类型冲突时报 `PLG-5001` 错误。
- **列表**：普通列表整表替换前层值。若要保留 Pack 继承的条目并追加或前置，请在支持的列表字段中使用 `$append` 或 `$prepend`（用于非列表时报 `PLG-5002` 错误）：

```yaml
spec:
  policy:
    $prepend: [no-curl]
```

省略 `Project.spec.default_domain` 时会自动推导唯一声明的 Domain。若需明确无默认 Domain，请写 `default_domain: null`；该编写期标记会在输出 IR 前移除。

## 4. `rules:` 简写与 Brief 模板

`rules:` 简写在 `--set` 覆盖与最终 IR 校验前确定性地展开为可溯源的 `Blueprint`、`Policy`、`Check`、`Brief`、`Shield` 与 `Watch` 资源，随时可通过 `plugness explain --compile` 查看展开结果。

Brief 模板采用封闭语法与确定性规范渲染，不执行任何模板侧 I/O。执行格式化时，`plugness fmt` 基于无损 CST 在保留注释与空行的前提下规范键序、引号与缩进。
