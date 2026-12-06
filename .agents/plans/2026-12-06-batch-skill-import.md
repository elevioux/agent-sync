# 批量导入 Skill（严格校验 + 逐个冲突确认）

日期：2026-12-06
状态：已实现（待验收）

## 目标

Library 的 skill 导入支持一次选择多个 skill 文件夹：

- 每个选中的文件夹 = 一个 skill
- 导入前严格校验 skill 格式
- 不合法的 skill 拒绝导入，批量中其他 skill 继续
- 遇到同名 skill 时逐个询问是否替换
- 最后汇总「成功 / 跳过 / 失败」

## 已确认决策

1. **批量模式 A**：多选 skill 文件夹，每个目录一个 skill
2. **校验策略 A（严格）**：结构或字段不合法就拒绝该 skill
3. **冲突处理 C**：逐个询问是否替换
4. 单个导入与批量导入使用同一套校验
5. UI 只提供文件夹多选；不新增「父目录自动扫描」模式

## 不在本次范围

- 父目录扫描导入（模式 B）
- 批量导入 MCP / Rule
- 批量「全部替换」
- 库内编辑 SKILL.md 时的保存校验（本次只校验导入）
- 校验已有库资产 / 已应用到 agent 的旧副本

## 当前行为

- 前端 `open({ multiple: false, directory: true })`，只能选一个目录
- 后端 `import_skill` 只接受一个 `source_path`
- 导入只检查路径存在、名称字符合法；不要求 `SKILL.md`、不校验 frontmatter
- 同名冲突时前端弹一次 confirm
- 选父目录会被当成一个 skill 整体复制

## 校验规则（严格）

对每个待导入 skill：

1. 必须是文件夹
2. 文件夹内必须有 `SKILL.md`
3. `SKILL.md` 必须是 UTF-8 文本
4. 必须有 YAML frontmatter（`---` 开头、`---` 结尾）
5. `name` 必填且合法：
   - 小写字母、数字、连字符
   - 长度 ≤ 64
   - 无首尾连字符、无连续连字符
   - 正则等价：`^[a-z0-9]+(?:-[a-z0-9]+)*$`
6. `description` 必填且非空，长度 ≤ 1024
7. 目录名与 frontmatter `name` 不一致**不阻止**（Pi 不强制；保持现有库名=目录名）
8. 其他 frontmatter 字段不校验、不修改
9. 独立 `.md` 文件不再是有效 skill 来源；UI 本来就只选文件夹
   - 例外：直接选中 `SKILL.md` 文件时，仍按它所在目录导入（保留现有后端能力）

校验失败返回明确错误，例如：

- `SKILL.md not found in <folder>`
- `SKILL.md must be UTF-8 text`
- `SKILL.md must start with YAML frontmatter`
- `SKILL.md is missing required field: name`
- `Invalid skill name "...": use lowercase letters, numbers, and hyphens (max 64)`
- `SKILL.md is missing required field: description`
- `Skill description must be 1-1024 characters`

## 后端改动

### 1. `frontmatter.rs` 增加只读解析

不新增 YAML 依赖，扩展现有轻量解析：

```rust
pub struct SkillFrontmatter {
    pub name: Option<String>,
    pub description: Option<String>,
}

pub fn skill_frontmatter(content: &str) -> Option<SkillFrontmatter>
```

支持：

- 顶层 `key: value`
- 单/双引号包裹的标量
- `description: |` / `>` 及带 `-`/`+` 的块标量
- 忽略缩进的嵌套字段（如 `metadata:` 下的内容）
- 忽略注释和空行

不支持完整 YAML（锚点、复杂结构），只用于读取 `name` / `description`。

### 2. `import_asset.rs` 导入前校验

在 `import_skill_to` 中，解析出 `(name, copy_root)` 后立即校验：

```rust
let (name, copy_root) = resolve_skill_source(source)?;
validate_skill_payload(&copy_root)?;
```

`validate_skill_payload`：

- 非目录 → 拒绝（独立 `.md` 文件）
- 找 `SKILL.md`
- 读取 UTF-8
- 调 `frontmatter::skill_frontmatter`
- 校验 name / description
- 错误信息包含具体原因

校验在「同名是否存在」判断之前，因此非法 skill 不会触发替换确认。

### 3. 修复 `ensure_agent_sync_marker` 破坏 frontmatter

当前实现会重写整个 frontmatter，嵌套 `metadata`、多行值、注释可能丢失。

改为文本级操作：

- 有 frontmatter：
  - 已有顶层 `agentSync:` → 只替换该行值为 `true`
  - 没有 → 在闭合 `---` 前插入 `agentSync: true`
  - 其他内容原样保留
- 无 frontmatter：
  - 在文件开头插入 `---\nagentSync: true\n---\n`
  - 保留原正文

这样应用 skill 时不会破坏用户 frontmatter。

## 前端改动

### 1. 多选文件夹

`importSkill()` 改为：

```ts
open({
  multiple: true,
  directory: true,
  title: "Select skill folders",
})
```

兼容返回值：

- `string[]` → 批量
- `string` → 包装成单元素数组
- `null` → 用户取消

### 2. 顺序处理每个 skill

逐个 `await`，避免并发写 catalog：

```ts
for (const path of paths) {
  try {
    await api.importSkill(path, false);
    imported.push(displayName(path));
  } catch (e) {
    if (String(e).includes("already exists")) {
      const replace = await confirm(`${e}\n\nReplace the existing skill?`);
      if (replace) {
        await api.importSkill(path, true);
        imported.push(displayName(path));
      } else {
        skipped.push(displayName(path));
      }
    } else {
      failed.push({ name: displayName(path), reason: String(e) });
    }
  }
}
```

- 校验失败（非 already exists）→ failed，不弹替换确认
- 用户取消替换 → skipped
- 替换再次失败 → failed
- 全部处理完后 `api.scanAssets()` 刷新列表

### 3. 导入结果汇总

新增状态：

```ts
const [importSummary, setImportSummary] = useState<null | {
  imported: string[];
  skipped: string[];
  failed: { name: string; reason: string }[];
}>(null);
const [importProgress, setImportProgress] = useState<string | null>(null);
```

UI：

- 导入中显示 `Importing 2/5: my-skill`
- 结束后显示汇总面板：
  - `Imported N · Skipped M · Failed K`
  - imported / skipped 名单
  - failed 列表：名称 + 原因
  - Dismiss 按钮
- 单条致命错误（如 scan 失败）仍走现有 error banner

按钮文案：`Import skill` → `Import skills`。

### 4. 路径显示名

加一个小工具函数，从 Windows / Unix 路径取最后一段作为 skill 名；仅用于 UI 展示，实际名称仍由后端决定。

## 冲突确认（C）

- 每个同名 skill 单独 `confirm`
- 文案包含后端错误（含 skill 名）与 `Replace the existing skill?`
- 确认 → `importSkill(path, true)`
- 取消 → 记录 skipped，继续下一个
- 不提供「全部替换」

## 同步与状态

- 批量导入只写 Library，不自动应用到 agent / project（与现有单个导入一致，导入后需再开关一次）
- 每个成功导入都会写入 catalog；顺序执行避免竞争
- 失败或跳过的 skill 不产生 catalog 条目 / 文件

## 测试计划

### Rust

`frontmatter.rs`：

- 解析普通 `name` / `description`
- 解析引号值
- 解析 `|` / `>` 块
- 缺少 frontmatter / 缺少字段返回 None
- `ensure_agent_sync_marker` 保留嵌套 metadata、注释、块标量，只增改 `agentSync`

`import_asset.rs`：

- 合法 skill 导入成功
- 缺 `SKILL.md` → 拒绝
- `SKILL.md` 非 UTF-8 → 拒绝
- 缺 `name` / `description` → 拒绝
- 非法 name（大写、空格、连续连字符、超长）→ 拒绝
- description 超长 → 拒绝
- `description: >` 块 → 通过
- 独立 `.md` 文件 → 拒绝
- 选中 `SKILL.md` 文件 → 导入其父目录
- 同名 replace 仍工作

更新现有测试 fixture：

- `import_skill_directory`
- `import_skill_md_copies_parent_folder`
- `import_markdown_file_creates_named_folder`（改为断言拒绝）
- `flows_test::write_skill_fixture`

### 前端（Vitest）

- 多选返回两个路径 → 两次 `importSkill`，汇总显示 Imported 2
- 一个冲突且 confirm=true → 第二次调用 replace=true
- 一个冲突且 confirm=false → skipped，其他继续
- 一个校验失败 → failed 列表显示原因，其他继续
- 取消文件夹选择 → 不调用 import
- 单个路径字符串返回值 → 正常导入

### E2E

- 不执行真实批量导入
- 现有窗口测试保持通过

## 文档

`.outline.md`：

- Skill 导入支持多选文件夹
- 导入严格校验：目录含 `SKILL.md`、frontmatter `name` / `description`、命名规范
- 校验失败逐个拒绝，冲突逐个确认
- 打 `agentSync` 标记不再重写原 frontmatter

`README.md`：

- 简短说明批量导入与校验

## 涉及文件

- `src-tauri/src/frontmatter.rs`
- `src-tauri/src/import_asset.rs`
- `src-tauri/src/flows_test.rs`
- `src/App.tsx`
- `src/App.css`（汇总面板样式）
- `src/App.flow.test.tsx`
- `.outline.md`、`README.md`

## 风险

- 轻量 frontmatter 解析不是完整 YAML；复杂 frontmatter 可能被拒绝。本次不引入 YAML 依赖，若后续需要完整兼容再评估
- 独立 `.md` 导入从「能导入」变为「拒绝」，属于行为变更；UI 当前选不到文件，影响很小
- 逐个冲突确认在大量同名 skill 时较繁琐，这是你选择的 C
- 批量循环使用现有单次命令，N 个 skill 会有 N 次 catalog 扫描；先保证正确性，量大再考虑批量命令

## 验收标准

1. 一次选中 3 个合法 skill 文件夹 → 3 个都导入，汇总显示 Imported 3
2. 其中 1 个缺 `SKILL.md` → 该条失败并显示原因，其余 2 个导入
3. 其中 1 个与库内同名 → 逐个确认；确认则替换，取消则 skipped
4. 非法 name / 缺 description 的 skill 不进入替换确认
5. 导入后 Library 列表刷新，勾选状态与之前一致
6. 应用 skill 到 agent 时，原 frontmatter 的嵌套字段不丢失
7. `npm run check`、`cargo fmt --check`、`npm run test:e2e` 全部通过

## 已确认

- 一并修复 `ensure_agent_sync_marker` 的 frontmatter 重写问题
- 独立 `.md` 文件导入改为拒绝
