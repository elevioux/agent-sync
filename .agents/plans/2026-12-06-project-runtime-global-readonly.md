# 项目 runtime 与全局继承只读

日期：2026-12-06
状态：已实现（待验收）

## 背景

Windows 原生文件夹选择器（Tauri dialog → rfd → `IShellItem::GetDisplayName(SIGDN_FILESYSPATH)`）返回的是文件系统路径。选择 WSL 文件夹时返回：

- `\\wsl$\<distro>\...`
- `\\wsl.localhost\<distro>\...`
- 可能带 `\\?\UNC\` 前缀

因此项目 runtime 可以直接从选择到的路径推断，不需要用户手输路径或额外选择发行版。

## 目标

- 项目带 runtime：Native 或某个 WSL 发行版
- 项目级 skill / MCP 跟随项目 runtime 写入
- 项目页只显示与项目 runtime 匹配的已添加 Agent
- 同 kind + 同 runtime 的全局 Agent 已启用某资产时，项目页该资产显示「已开启 + 只读」
- MCP 与 skill 同规则
- 不自动删除项目里已有的副本，由用户手动处理
- 旧项目默认 Native

## 路径与 runtime 识别

`path_util::parse_project_path`：

- `C:\...`、`\\server\share\...`、`\\?\C:\...` → Native
- `\\wsl$\<distro>\...`、`\\wsl.localhost\<distro>\...`、`\\?\UNC\...` → WSL + Linux 路径
- 纯 Linux 路径 `/home/...` 不含发行版信息，拒绝并提示使用 `\\wsl$\<distro>\...`

WSL 项目的 `ProjectTarget.path` 存 Linux 路径；Native 项目存规范化 Windows 路径。

## 数据模型

```rust
ProjectTarget {
    id: String,
    #[serde(default)]
    runtime: Runtime, // 旧数据默认 Native
    path: String,
    name: String,
    agents: Vec<ProjectAgentBinding>,
}
```

`ProjectAgentBinding` 仍按 kind 存储；项目 runtime 固定，因此同一项目内不需要再区分 runtime。

## 后端行为

- `add_project`：
  - 解析路径得到 runtime + 规范化路径
  - Native 用 `Path::is_dir` 校验
  - WSL 用 `runtime::path_is_dir` 通过 `wsl -d` 校验
  - 项目名取路径最后一段（兼容 Windows / Linux 分隔符）
- `apply_project_toggle`：
  - 使用 `project.runtime` 写入项目路径
  - 若同 kind + 同 runtime 的全局 Agent 已启用该资产，enable 请求直接 no-op（UI 也应禁用）
  - disable 仍允许，保证 Library Off / Delete 能清理项目托管副本
- `list_external_assets` 项目范围使用 `project.runtime`
- `save_mcp` 改名的 blocked / drop 使用 `project.runtime`
- `discover::list_project_installed` 接收 runtime 参数

## 前端行为

- `ProjectTarget.runtime` 类型
- `projectAgentOptions` 只包含 runtime 与项目一致的 Agent kind
- 没有匹配 Agent 时提示「Add an agent for this runtime first.」
- 计算 `projectGlobalAgent`（同 kind + 同 runtime）与其已启用资产集合
- `TogglePanel` 新增 `lockedOnIds`：
  - 全局已启用资产：checkbox checked + disabled，标签 `On (global)`，meta 标注「Enabled globally (read-only)」
  - 不显示项目侧 stale 的 Skipped / Error 状态
- 项目标题显示 `path · runtimeLabel`
- 项目自身的 toggle 状态保留；全局锁定期间不写入，解锁后恢复可编辑

## 已知取舍

- 全局启用时不会自动删除项目里已有的托管副本；可能仍覆盖全局，按用户要求手动处理
- 全局锁定期间项目 toggle 状态保留，解锁后恢复
- WSL 项目依赖系统文件夹选择器能浏览 `\\wsl$` / `\\wsl.localhost`；返回 UNC 后由后端转换
- 纯 Linux 路径入口不提供（避免无法确定发行版）

## 测试

- `path_util`：Native、网络 UNC、`\\wsl$`、`\\wsl.localhost`、`\\?\UNC`、纯 Linux 路径拒绝
- `models`：旧项目缺少 runtime 时默认 Native
- `runtime`：`path_is_dir` Native
- `apply`：`project_name_from_path` 兼容 Windows / Linux
- `commands`：
  - 同名 + 同 runtime 全局启用时，项目 enable no-op
  - 其他 runtime 全局启用不影响当前项目
  - 项目路径缺失时报 Error 且不重建
- 前端：
  - Native 项目被 Native 全局 Agent 锁定
  - WSL 全局 Agent 不影响 Native 项目
  - WSL 项目被同发行版 WSL Agent 锁定
  - 没有匹配 runtime 的 Agent 时显示提示

## 验收

1. 选择 `\\wsl.localhost\Ubuntu\home\lin\proj` 添加项目 → runtime 为 WSL Ubuntu，路径显示 Linux
2. 项目页只出现 WSL Ubuntu 的 Agent kind
3. 项目级 skill / MCP 写到 `/home/lin/proj/...`
4. 同 kind + 同 runtime 全局已启用 → 项目 checkbox 只读且显示 On (global)
5. Native 项目的全局判定不受 WSL Agent 影响
6. Library Off / Delete 仍能清理项目托管副本
7. `npm run check`、`cargo fmt --check`、`npm run test:e2e` 通过
