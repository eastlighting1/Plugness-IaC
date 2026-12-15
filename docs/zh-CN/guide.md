# YAML 前端用户指南

> 语言: [English](../en/guide.md) | [한국어](../ko/guide.md) | **简体中文**

本指南基于经 `frontends.lock` 校验的 `plugness` 核心与 `plugness-frontend-yaml` 可执行文件。请在项目目录中运行命令或通过 `--root <directory>` 指定目录。

## 层级 0 — 选择预设

```powershell
plugness init --frontend yaml --preset code-worker
plugness pack lock
plugness validate
```

提供 7 个内置预设：`starter`、`readonly`、`code-worker`、`reviewer`、`net-closed`、`shield-basic`、`multi-agent`，详见 [内置 Pack 与预设](packs-and-presets.md)。`.plugness/packs.lock` 由核心托管，前端只返回文件计划而不直接写盘。

## 层级 1 — 添加 Policy 与导出编辑器 Schema

创建 `.plugness/policies/no-curl.yaml`：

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

将 `no-curl` 加入 Blueprint 的有序 `spec.policy` 列表（使用 `$prepend` 或 `$append` 保留 Pack 策略）。Policy 顺序敏感，先命中的 `deny` 不会被后续规则覆盖。

```powershell
plugness schema export
plugness fmt --check
plugness validate
plugness explain PLG-3104
```

- `schema export` 在 `.plugness/schema/` 生成无远程 `$ref` 的编辑器 Schema。
- `fmt --check` 为只读检查；`fmt --yes` 由核心带备份写入格式化结果。

## 层级 2 — 运维资源与 `rules:` 简写

在 `.plugness/<kind>/` 目录下编写 `Egress`、`Budget`、`Routes`、`Operations` 与 `Watch` 资源：

| 资源 | 配置内容 | 挂载位置 |
| --- | --- | --- |
| `Egress` | 允许的目标地址、协议与强制级别 | `Blueprint.spec.egress` |
| `Budget` | 会话/轮次花费上限与价格表 | `Blueprint.spec.budget` |
| `Routes` | 跨域路由规则与意图路由 | `Project` 域与路由引用 |
| `Operations` | 分配、调度与扩缩容参数 | 项目运维资源 |
| `Watch` | 指标、告警与 OTLP 导出 | 告警 `blueprint` 引用 |

依次执行 `plugness plan --host codex`（或 `claude`）、`doctor --probe` 实测、`apply --dry-run` 预览、`apply --yes` 应用，并用 `drift` 监测受管文件漂移。

## 层级 3 — Connector、冻结与互转

- Connector 工具在 `.plugness/connectors/` 声明，在 `Blueprint.spec.tools` 中以 `<connector>.<tool>` 授权；凭据一律使用 `secret://name` 引用，严禁内联明文密钥。
- 通过规范 IR 冻结与转换：

```powershell
plugness freeze
plugness golden verify sha256:<golden-id>
plugness diff sha256:<golden-id> sha256:<other-id>
plugness convert --to onto --out ontology-copy
```

`golden verify` 一致返回 `0`，漂移返回 `10`。`convert` 经由目标前端重新编译校验一致后才报告 `roundtrip_verified`。
