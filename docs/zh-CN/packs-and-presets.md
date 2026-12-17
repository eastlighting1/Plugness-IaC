# 内置 Pack 与预设

> 语言: [English](../en/packs-and-presets.md) | [한국어](../ko/packs-and-presets.md) | **简体中文**

`plugness-iac` 内置 **6 个版本化 Pack**（通过 `spec.use: [plugness:pack/<name>@1]` 引用）与 **7 个初始化预设**（`plugness init --frontend yaml --preset <name>`）。所有 Pack 均保持默认拒绝（fail-closed）且默认关闭网络访问。

## 内置 Pack (`plugness-iac/packs/`)

| Pack 引用 | 用途 |
| --- | --- |
| `plugness:pack/starter@1` | 通用 Project 默认值（默认 Domain 与标准 Class 基线） |
| `plugness:pack/readonly@1` | 只读 Blueprint 默认值与拒绝写入 Policy |
| `plugness:pack/code-worker@1` | 限定在 Workcell 边界内的代码编辑与测试基线 |
| `plugness:pack/reviewer@1` | 结构化代码评审 Policy、Check 与评审默认值 |
| `plugness:pack/net-closed@1` | 严格断网基线（`web: off`，关闭外部出站） |
| `plugness:pack/shield-basic@1` | 阻断密钥/PII 泄露的基础 Input 与 Output Shield |

可通过 CLI 查看、弹出（eject）或锁定 Pack：

```sh
plugness pack list
plugness pack show code-worker --version 1
plugness pack eject code-worker --version 1
plugness pack lock
```

## 初始预设 (`plugness-iac/presets/`)

| 预设 | 生成的 Blueprint | 典型场景 |
| --- | --- | --- |
| `starter` | `assistant` | 最小只读助手起点 |
| `readonly` | `explorer` | 带拒绝写入 Policy 的仓库只读探索 |
| `code-worker` | `coder` | 隔离 Workcell 中的代码实现工作者 |
| `reviewer` | `reviewer` | 带结构化 Check 与 Brief 的代码审查员 |
| `net-closed` | `offline-worker` | 完全断网的执行环境 |
| `shield-basic` | `guarded-worker` | 默认启用 Input/Output Shield 的工作者 |
| `multi-agent` | 多角色（`agents.yaml`） | Main 与 Sub-agent 委派协作配置 |

全部 7 个预设在 `plugness-onto` 中均有镜像，在两个前端编译后生成完全一致的规范化 IR 快照。
