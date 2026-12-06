# 项目级 Skill / MCP 启用

日期：2026-12-06
状态：已实现（待验收）

## 目标

Projects 页支持对 Library 中的 **skill / MCP** 单独启用，直接写入该项目目录下对应 Agent 的项目级配置，不要求也不修改 Agents 页中该资产的全局勾选。

## 已确认决策

1. **粒度**：按 Agent 类型分别一套。同一项目内 Cursor / Claude / Codex / Pi 各自维护勾选和项目文件。
2. **Agent 候选**：项目页只列出 Agents 页已添加的 Agent 类型（现状 B）。项目级启用不要求该资产在全局 Agent 上勾选。
3. **库同步**：Library 的全局 Off / On / 删除 / 编辑同步到项目副本，与 Agents 页行为一致。
4. **规则**：Rule 仍然只作用于 Agents 全局，项目级不提供规则。

## 不在本次范围

- 项目级 Rule
- 项目目录内资产的导入 / 编辑（项目页仍只读展示未托管资产）
- 项目级 WSL runtime（项目文件始终写本机路径）
- 修改 `state.json` 结构（复用已有 `ProjectAgentBinding.toggles`）

## 当前实现基础

- `models.rs` 已有 `ProjectTarget.agents: Vec<ProjectAgentBinding>`，其中 `ProjectAgentBinding { kind, toggles }` 可直接复用。
- `apply.rs::apply_asset` 已支持 `project: Some(path)` 写入 skill / MCP；Rule + project 已返回错误。
- 各 adapter 已实现项目路径：
  - Cursor：`.cursor/skills`、`.cursor/mcp.json`
  - Claude：`.claude/skills`、`.mcp.json`
  - Codex：`.codex/skills`、`.codex/config.toml`
  - Pi：`.pi/skills`、`.pi/mcp.json`
- 当前缺口：`commands.rs::apply_toggle_request` 明确拒绝 project scope；项目页只读；库级清理只遍历 agents。

## 数据模型

不新增表 / 不迁移 state。

```rust
ProjectAgentBinding {
    kind: AgentKind,
    toggles: HashMap<String, AssetToggle>,
}
```

绑定按需创建：项目 + Agent 类型第一次勾选时 push 一个 binding；关闭时不创建空 binding。

项目文件固定使用 `Runtime::Native`。

## 后端改动

### 1. `ToggleRequest` 增加项目所需字段

```rust
pub struct ToggleRequest {
    pub scope: String,
    pub target_id: String,
    pub asset_id: String,
    pub enabled: bool,
    #[serde(default)]
    pub agent_kind: Option<AgentKind>,
}
```

- agent scope：`agent_kind` 为 `None`
- project scope：`agent_kind` 必填

### 2. `apply_toggle_request` 支持 project

新增 project 分支：

- `asset.kind == Rule` → 返回错误「Rules only apply to agents, not projects.」
- 未启用且 `library_enabled == false` → 返回错误（与 agent 一致）
- 查找项目，取 `agent_kind`
- 使用 `apply::apply_asset(repo, asset, kind, &Runtime::Native, Some(project_path), enabled)`
- 在 `project.agents` 中查找 / 创建该 kind 的 binding，写入 toggle 结果
- disable 且 binding 不存在 → 直接返回，不创建空 binding

### 3. `checked_toggle_targets` 纳入项目

除 agents 外，遍历 `state.projects[].agents[]`：

```rust
ToggleRequest {
    scope: "project",
    target_id: project.id,
    asset_id,
    enabled: false,
    agent_kind: Some(binding.kind),
}
```

影响现有流程，全部自动获得项目清理能力：

- `set_library_asset_enabled` Off：项目副本 uncheck + 删除托管副本
- `delete_library_asset`：项目副本 uncheck + 清理后再删库
- `resync_checked_asset`（编辑 skill / MCP 后）：重新同步项目副本
- `clear_asset_toggles` 已会清理 project toggles，无需改动

### 4. MCP 改名的项目处理

`save_mcp` 改名逻辑目前只处理 agents。需要扩展到项目：

- 改名前的同名未托管检测：agent 全局 + 项目配置都检查
- 改名后删除旧 key：agent 全局 + 项目配置都删除

建议把 `apply.rs` 中：

```rust
agent_mcp_key_blocked(kind, runtime, name)
drop_managed_agent_mcp(kind, runtime, name)
```

泛化为：

```rust
mcp_key_blocked(kind, runtime, project: Option<&Path>, name)
drop_managed_mcp(kind, runtime, project: Option<&Path>, name)
```

`save_mcp` 从 `checked_toggle_targets` 构建 drop 目标：

- agent：runtime 取 agent 的 runtime，project = None
- project：runtime = Native，project = Some(project.path)

### 5. 项目外部资产列表排除托管项

`discover::list_project_installed` 当前 `include_managed = true`，会把本工具托管的副本也当外部资产展示。

改为只列未托管项（`include_managed = false`），避免与勾选列表重复。必要时改名为 `list_project_external`。

## 前端改动

### 1. IPC 类型

`src/ipc.ts` 与 `src/api.ts` 的 `toggleAsset` 增加：

```ts
agent_kind?: AgentKind
```

请求体包含 `agent_kind: req.agent_kind ?? null`。

`src/ipc.contract.test.ts` 增加 project scope 样例。

### 2. 项目页 UI

把项目页从「只读资产列表」改为 Agents 页同款结构：

- `TogglePanel`：Library 中的 skill / MCP 可勾选
- `ExternalAssetsPanel`：项目内未托管资产只读展示

新增状态与派生：

```ts
const selectedProjectBinding = selectedProject?.agents.find(
  (binding) => binding.kind === selectedProjectKind,
);
const projectToggles = selectedProjectBinding?.toggles ?? {};
```

新增 `onToggleProject(assetId, enabled)`：

```ts
api.toggleAsset({
  scope: "project",
  target_id: selectedProject.id,
  agent_kind: selectedProjectKind,
  asset_id: assetId,
  enabled,
});
```

复用 `toggleLock` / `busy` / `setError`。

### 3. 文案与组件复用

- `TogglePanel` 恢复 `scope: "agent" | "project"` 参数，仅用于提示文案和外部列表标题
- `assetHint` 增加 scope：
  - agent：复制到 Agent 全局目录
  - project：复制到项目目录
- `ExternalAssetsPanel` 标题按 scope 显示：
  - agent：「Already on agent」
  - project：「Already in project」
- 项目 tabs 仍只有 Skills / MCP

### 4. 项目页 Agent 候选（B）

保持现状：`projectAgentOptions` 只来自 `state.agents` 中已出现的 kind。

若某 kind 的 Agent 被全局移除：

- 项目 binding 保留在 state 中，不删除
- UI 暂时无法选择该 kind
- Library Off / 删除仍会通过 `checked_toggle_targets` 清理它
- 重新在 Agents 添加该 kind 后，项目勾选重新可见

## 同步语义

| 操作 | 项目里的行为 |
|---|---|
| 项目勾选 skill | 复制到项目对应目录，SKILL.md 写入 `agentSync: true` |
| 项目取消 skill | 仅删除带 `agentSync` 标记的副本；未托管目录跳过 |
| 项目勾选 MCP | 合并到项目配置文件，写入 `_agentSync` / managed 注释 |
| 项目取消 MCP | 仅删除本工具管理的条目；同名未托管条目不覆盖、不删除 |
| Library Off | 强制 uncheck 项目，删除托管副本；禁止再次勾选 |
| Library On | 只解锁，项目需要重新勾选 |
| Library 删除 | 先清理项目托管副本和勾选，再删库 |
| Library 编辑 skill / MCP | 已启用的项目副本自动重新同步 |
| Library 重命名 MCP | 删除项目配置中的旧 key，写入新 key；未托管同名项阻止改名 |

## 边界与兼容

- 已有 `state.json` 不含 project bindings 时按空处理，首次勾选自动创建
- `agent_kind` 缺失的 project 请求返回明确错误
- 项目文件夹被移动 / 删除：`apply_asset` 返回 Error 状态并显示在列表里，不影响其他资产
- 项目页只展示已添加 Agent 的 kind；后端不强制限制 kind，以兼容全局移除后的清理
- 不自动删除用户手写的项目配置
- 不做 project 级 WSL

## 测试计划

### Rust

新增 `commands.rs` 单测（直接调用 `apply_toggle_request`，用临时 repo + 临时项目目录）：

- 项目 skill 勾选写入 `<project>/.cursor/skills/x/SKILL.md`，带标记；取消后删除
- 项目 skill 目标已存在且未托管 → Skipped，不覆盖
- 项目 MCP 勾选写入 `<project>/.cursor/mcp.json`；取消只删托管条目
- project + Rule → 错误
- library 关闭时项目勾选 → 错误
- `checked_toggle_targets` 同时返回 agent 和 project 目标，project 带 `agent_kind`

`apply.rs`：

- MCP 改名 helper 在 project 路径下的 blocked / drop 行为

`discover.rs`：

- `list_project_installed` 排除托管项，更新现有测试

### 前端（Vitest + Testing Library）

- 项目页展示 Library skill / MCP 复选框
- 勾选调用 `toggleAsset`，参数包含 `scope: "project"`、`target_id`、`agent_kind`、`asset_id`
- 取消勾选同样正确
- Library 关闭时复选框 disabled
- 项目内未托管资产仍出现在外部列表
- 项目页 Agent 下拉只包含 Agents 页已添加的 kind

### E2E

- 不点击项目勾选，避免写入真实项目
- 只验证项目页能渲染勾选列表 / Agent 下拉

## 文档

更新 `.outline.md`：

- 项目页从「只读列出」改为「按 Agent 类型勾选 Library 的 skill / MCP，写入项目目录，独立于全局勾选」
- 补充 Library Off / 删除 / 编辑同步项目副本
- 明确 Rule 仍只作用于 Agents 全局

更新 `README.md` 项目页描述。

## 涉及文件

- `src-tauri/src/commands.rs`：ToggleRequest、apply_toggle_request、checked_toggle_targets、save_mcp 改名、list_external_assets
- `src-tauri/src/apply.rs`：MCP blocked/drop 泛化
- `src-tauri/src/discover.rs`：项目外部资产排除托管
- `src/ipc.ts`、`src/api.ts`、`src/ipc.contract.test.ts`
- `src/App.tsx`、`src/App.flow.test.tsx`
- `src/rules.ts`（若 assetHint / 文案需要）
- `.outline.md`、`README.md`

## 风险

- `apply_toggle_request` 同时处理 agent / project 两种 scope，函数会变长；实现时拆成 `apply_agent_toggle` / `apply_project_toggle` 两个内部函数，降低出错概率
- MCP 改名涉及 agent + project 两套路径，必须补测试，避免旧 key 残留
- 项目页复用 `TogglePanel` 后，空状态、外链、library disabled 的展示要逐项检查
- 写项目文件属于对外部目录的写操作；所有删除仍只针对本工具标记的内容

## 验收标准

1. `aerith` 项目选择 Pi → MCP 页可勾选 Library 的 MCP，写入 `.pi/mcp.json`，Pi 的全局 `~/.pi/agent/mcp.json` 不变。
2. 同一项目切换 Cursor，可单独勾选另一套 skill / MCP，写入 `.cursor/`。
3. 项目取消勾选只删除本工具管理的副本 / 条目，用户手写内容保留。
4. Library Off / 删除 / 编辑会同步到项目已启用副本。
5. 项目页不出现 Rules tab；后端拒绝 project + Rule。
6. 项目页只列出 Agents 页已添加的 Agent 类型。
7. `npm run check`、`cargo fmt --check`、`npm run test:e2e` 全部通过。
