# YAML 前端用户指南

> 语言: [English](../en/guide.md) | [한국어](../ko/guide.md) | **简体中文**

本指南基于经 `frontends.lock` 校验的 `plugness` 核心与 `plugness-frontend-yaml` 可执行文件。请在项目目录中运行以下命令，或通过 `--root <directory>` 指定目录。

## 层级 0：选择预设

```sh
plugness init --frontend yaml --preset code-worker
plugness pack lock
plugness validate
```

提供 7 个内置预设：`starter`、`readonly`、`code-worker`、`reviewer`、`net-closed`、`shield-basic`、`multi-agent`，详见 [内置 Pack 与预设](packs-and-presets.md)。`.plugness/packs.lock` 由核心管理，前端只返回文件计划而不直接写盘。

## 层级 1：添加 Policy 与导出编辑器 Schema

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

将 `no-curl` 加入 Blueprint 的有序 `spec.policy` 列表（使用 `$prepend` 或 `$append` 保留 Pack 策略）。Policy 按声明顺序生效，先命中的 `deny` 不会被后续规则覆盖。

```sh
plugness schema export
plugness fmt --check
plugness validate
plugness explain PLG-3104
```

`schema export` 会在 `.plugness/schema/` 下生成无远程 `$ref` 的本地编辑器 Schema。`fmt --check` 仅执行只读格式检查，而 `fmt --yes` 会经由核心在备份后写入格式化结果。

## 层级 2：运维资源与 `rules:` 简写

当项目需要超出基础 Blueprint 与 Policy 的运维控制时，可在对应的 `.plugness/<kind>/` 目录中声明运维资源。`Egress` 用于配置允许的目标地址、协议与强制级别并挂载到 `Blueprint.spec.egress`，`Budget` 则声明会话与轮次花费上限及价格表并挂载到 `Blueprint.spec.budget`。

在多域或守护进程托管场景下，`Routes` 负责定义 `Project` 域之间的跨域路由规则与请求映射，`Operations` 控制项目运维资源的分配、调度与扩缩容参数，`Watch` 则配置指标、告警与按需启用的 OTLP 导出，并通过告警 `blueprint` 引用关联目标角色。

依次执行 `plugness plan --host codex`（或 `claude`）审查变更、`doctor --probe` 检测宿主能力、`apply --dry-run` 预览、`apply --yes` 应用，并用 `drift` 监测受管文件漂移。

## 层级 3：Connector、冻结与互转

Connector 工具在 `.plugness/connectors/` 中声明，并在 `Blueprint.spec.tools` 中以 `<connector>.<tool>` 授权；凭据一律使用 `secret://name` 引用，严禁内联明文密钥。

通过规范 IR 执行冻结与格式转换：

```sh
plugness freeze
plugness golden verify sha256:<golden-id>
plugness diff sha256:<golden-id> sha256:<other-id>
plugness convert --to onto --out ontology-copy
```

`golden verify` 一致返回 `0`，存在源漂移返回 `10`。`convert` 经目标前端重新编译校验一致后才报告 `roundtrip_verified`。
