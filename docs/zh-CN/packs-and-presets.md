# 内置 Pack 与预设

> 语言: [English](../en/packs-and-presets.md) | [한국어](../ko/packs-and-presets.md) | **简体中文**

`plugness-iac` 内置 **6 个版本化 Pack**（通过 `spec.use: [plugness:pack/<name>@1]` 引用）与 **13 个初始化预设**（`plugness init --frontend yaml --preset <name>`）。所有 Pack 均保持默认拒绝原则，且默认关闭网页与网络访问。

## 内置 Pack (`plugness-iac/packs/`)

Pack 是可通过 `spec.use` 复用的版本锁定基线，能够避免团队反复抄写样板配置：

- **项目通用基线**
  - `plugness:pack/starter@1`：提供默认 Domain 与标准 Class 基线等通用 Project 默认值。
- **只读分析与代码审查**
  - `plugness:pack/readonly@1`：提供只读 Blueprint 默认值与拒绝写入 Policy。
  - `plugness:pack/reviewer@1`：内置结构化代码评审 Policy、Output Check 与评审默认值。
- **代码实现与运行隔离**
  - `plugness:pack/code-worker@1`：定义限定在 Workcell 边界内的代码编辑与测试基线。
  - `plugness:pack/net-closed@1`：建立严格断网基线（`web: off` 并关闭外部出站）。
  - `plugness:pack/shield-basic@1`：叠加基础 Input 与 Output Shield，默认拦截密钥与 PII 泄露。

可通过 CLI 查看、弹出（eject）为可编辑本地文件，或锁定任意内置 Pack：

```sh
plugness pack list
plugness pack show code-worker --version 1
plugness pack eject code-worker --version 1
plugness pack lock
```

## 初始预设 (`plugness-iac/presets/`)

Pack 用于分层复用，而预设会直接生成绑定好对应 Pack 与起始 Blueprint 的完整项目目录，开箱即可校验与修改：

| 预设 | 生成的 Blueprint | 典型场景 |
| --- | --- | --- |
| `starter` | `assistant` | 最小只读助手起点 |
| `readonly` | `explorer` | 带拒绝写入 Policy 的仓库只读探索 |
| `code-worker` | `coder` | 隔离 Workcell 中的代码实现工作者 |
| `reviewer` | `reviewer` | 带结构化 Check 与 Brief 的代码审查员 |
| `net-closed` | `offline-worker` | 完全断网的执行环境 |
| `shield-basic` | `guarded-worker` | 默认启用 Input/Output Shield 的工作者 |
| `multi-agent` | 多角色（`agents.yaml`） | Main 与 Sub-agent 委派协作配置 |
| `paper-writing` | `lead`、`researcher`、`writer`、`reviewer` | 论文写作流程的完整配置 |
| `market-research` | `lead`、`scout`、`writer` | 市场与竞品调研 |
| `bug-fix` | `lead`、`implementer`、`reviewer` | 含自动测试与审查的缺陷修复 |
| `data-analysis` | `lead`、`analyst`、`writer` | 基于固定查询的数据分析报告 |
| `translation` | `lead`、`translator`、`reviewer` | 文档翻译与对照审校 |
| `customer-support` | `product-support`、`order-support` | 需人工批准回复的客户支持 |

全部 13 个预设在 `plugness-onto` 中均有镜像，在两个前端编译后生成完全一致的规范化 IR 快照。
