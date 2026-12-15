# Strict YAML 语法、合并规则与 `rules:` 简写

> 语言: [English](../en/syntax-and-merge.md) | [한국어](../ko/syntax-and-merge.md) | **简体中文**

`plugness-iac` 将 YAML 1.2 严格限定为确定性且可审计的子集，防止配置借助隐式标签、锚点别名或文件系统逃逸隐藏行为。

## 1. Strict YAML 限制与上限

| 规则 | 行为 |
| --- | --- |
| 锚点（`&`）、别名（`*`）、合并键（`<<`） | **拒绝**（`PLG-2xxx`）— 防止 YAML 炸弹与隐式引用 |
| 自定义 YAML 标签（`!custom`） | **拒绝** |
| 重复映射键 | 附首次定义行号 **拒绝**（`PLG-2001`） |
| 双向（bidi）控制字符与非法 UTF-8 | 在键、值、注释中一律 **拒绝** |
| 十进制金额 | 保留原始字面文本，绝不经二进制浮点数转换 |
| 规模上限 | 单文件 1 MiB、项目总输入 16 MiB、最多 1,024 个文件与 2,048 个 IR 资源 |
| 文件系统边界 | 拒绝跳出项目根目录的符号链接/联接点；`file://` 仅限根目录内且不做环境变量插值 |

## 2. 文件发现与 `include`

1. 入口文件：`plugness.yaml`（`kind: Project`）。
2. 类型目录：13 个 `.plugness/<kind>/` 目录下的直接 `.yaml` 文件（`blueprints`、`briefs`、`policies`、`shields`、`checks`、`connectors`、`egress`、`knowledge`、`caches`、`budgets`、`routes`、`operations`、`watch`）。类型目录中禁止子目录（`PLG-1007`）。
3. 显式包含：`Project.spec.include` 非传递地加载指定文件或目录直接子级 `.yaml` 文件（用于 `Extension` 声明或自定义团队目录）。

## 3. 分层合并语义

各层按从低到高优先级确定性折叠：
1. 内置 Pack（按 `spec.use` 声明顺序）
2. 项目默认值
3. 资源显式声明（如 `Blueprint`）
4. `rules:` 简写展开
5. CLI `--set` 覆盖（`--golden` 模式禁止）

合并规则：
- **标量**：后层替换前层。
- **映射**：按键递归合并，类型冲突报错（`PLG-5001`）。
- **列表**：普通列表整表替换；支持的列表字段可使用 `$append` 与 `$prepend`（用于非列表报 `PLG-5002`）。
- **`default_domain`**：省略时自动推导唯一声明的 Domain；若需明确无默认 Domain，写 `default_domain: null`（编写期标记，输出 IR 前移除）。

## 4. `rules:` 简写与 Brief 模板

- `rules:` 简写在 `--set` 与最终 IR 校验前确定性展开为 `Blueprint`、`Policy`、`Check`、`Brief`、`Shield` 与 `Watch` 资源，可通过 `plugness explain --compile` 检查。
- Brief 模板使用封闭语法与确定性规范渲染，不执行模板侧 I/O。
- `plugness fmt` 基于无损 CST 在保留注释与空行的前提下规范键序、引号与缩进。
