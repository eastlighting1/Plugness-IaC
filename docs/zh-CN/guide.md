# YAML 前端用户指南

> 语言: [English](../en/guide.md) | [한국어](../ko/guide.md) | **简体中文**

本指南基于经 `frontends.lock` 校验的 `plugness` 核心与 `plugness-frontend-yaml` 可执行文件。请在项目目录中运行以下命令，或通过 `--root <directory>` 指定目录。

## 层级 0：选择预设

使用预设生成可立即校验的项目骨架，然后锁定内置 Pack 哈希并执行校验：

```sh
plugness init --frontend yaml --preset code-worker
plugness pack lock
plugness validate
```

共提供 7 个内置预设：`starter`、`readonly`、`code-worker`、`reviewer`、`net-closed`、`shield-basic`、`multi-agent`（详见 [内置 Pack 与预设](packs-and-presets.md)）。`.plugness/packs.lock` 由核心管理，前端仅返回文件计划而不直接写盘。

## 层级 1：添加 Policy 与导出编辑器 Schema

创建 `.plugness/policies/no-curl.yaml`，阻止通过 `Bash` 执行 `curl`：

```yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: no-curl}
spec:
  rules:
    - id: block-curl
      tool: Bash
      match: {argv: [curl, "**"]}
      decide: deny
      reason: Network access is not part of this task.
```

将 `no-curl` 加入 Blueprint 的有序 `spec.policy` 列表。普通 YAML 列表会整表替换 Pack 继承的列表，因此应使用 `$prepend` 或 `$append` 保留内置 Pack 策略：

```yaml
spec:
  policy:
    $prepend: [no-curl]
```

Policy 按声明顺序求值，先命中的 `deny` 不会被后续规则覆盖。接着导出本地 Schema、检查格式、校验配置并查阅诊断信息：

```sh
plugness schema export
plugness fmt --yes
plugness fmt --check
plugness validate
plugness explain PLG-3104
```

`schema export` 会在 `.plugness/schema/` 下生成无远程 `$ref` 的本地编辑器 Schema。`fmt --check` 仅执行只读格式检查，而 `fmt --yes` 会经由核心在备份后写入格式化结果。

## 层级 2：运维资源与宿主检测

当项目需要超出基础 Blueprint 与 Policy 的运维控制时，在 `.plugness/<kind>/` 目录中声明运维资源并挂载到对应位置：

| 资源类型 | 配置内容 | 挂载位置 |
| --- | --- | --- |
| `Egress` | 允许的目标地址、协议与强制级别 | `Blueprint.spec.egress` |
| `Budget` | 会话与轮次花费上限及价格表 | `Blueprint.spec.budget` |
| `Routes` | 跨域路由规则与请求意图映射 | `Project` 域定义 |
| `Operations` | 分配、调度与扩缩容策略 | 项目运维资源 |
| `Watch` | 指标采集、告警与 OTLP 导出 | 告警目标 `blueprint` 引用 |

依次审查变更计划、检测宿主实测能力、预览并应用变更，最后监测文件漂移：

```sh
plugness plan --host codex
plugness doctor --probe --host codex
plugness apply --host codex --dry-run
plugness apply --host codex --yes
plugness drift
```

## 层级 3：Connector、冻结与互转

Connector 工具在 `.plugness/connectors/` 中声明，并在 `Blueprint.spec.tools` 中以 `<connector>.<tool>` 授权。凭据一律使用 `secret://name` 引用，严禁内联明文密钥。

通过规范 IR 将已校验配置冻结为不可变 Golden Image，或转换为本体项目：

```sh
plugness freeze
plugness golden verify sha256:<golden-id>
plugness diff sha256:<golden-id> sha256:<other-id>
plugness convert --to onto --out ontology-copy
```

`golden verify` 一致时返回 `0`，存在源漂移时返回 `10`。`convert` 经目标前端重新编译校验一致后才报告 `roundtrip_verified`。

## 下一步

- 解析限制、分层合并顺序与 `rules:` 简写：[Strict YAML 语法与合并](syntax-and-merge.md)
- 内置 6 个 Pack 与 7 个预设对比：[内置 Pack 与预设](packs-and-presets.md)
