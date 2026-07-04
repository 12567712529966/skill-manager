# Skill Registry 使用说明

`skillmgr` 是一个本地优先的 Agent Skill 注册中心，支持通过 CLI 和 Web UI 管理 Codex/Claude 技能。它提供安装、发布、搜索、导出、同步和冲突检测等核心能力。

## 环境准备

- **Rust 与 Cargo**：推荐 1.96+，从 [rustup.rs](https://rustup.rs) 安装。
- **Node 与 npm**：仅 Web UI 构建需要，推荐 Node 22+。
- **仓库克隆**：所有命令在仓库根目录执行。

```bash
git clone <this-repo> && cd <repo-root>
```

Web 前端代码位于 `web/` 目录，独立构建为静态资源后由 `skillmgr serve` 加载。

## 快速开始

### 1. 初始化本地 registry

```bash
# 使用默认平台数据目录 (macOS: ~/Library/Application Support/skillmgr/)
cargo run -p skillmgr-cli -- init

# 或指定自定义数据目录
cargo run -p skillmgr-cli -- --data-dir ./my-registry init
```

### 2. 查看 registry 状态

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry status
```

输出示例：`data_dir`, `initialized`, `package_count`, `sync_manifest_exists`, `managed_file_count`, `unmanaged_conflict_count`。

### 3. 导入技能

#### 方式 A：从本地 canonical 目录添加

准备一个包含以下文件的目录：

```
my-skill/
├── skill.toml      # 技能元数据
└── content.md      # 技能内容（非空）
```

`skill.toml` 最小示例：

```toml
id = "my-skill"
name = "My Skill"
type = "skill"
category = "coding"
scope = "user"
version = "0.1.0"
```

支持的可选字段：`description`（字符串）、`tags`（字符串数组）、`compatibility`（字符串，如 `"claude,codex"`）。

约束：
- `id` 必须为 ASCII 小写 slug：`[a-z0-9][a-z0-9._-]*`
- `version` 必须为合法 SemVer
- `type` 只能为 `"skill"`（本地目录加载仅支持 skill 类型）
- `scope` 可选 `"user"`、`"project"`、`"both"`
- `tags` 每个 tag 同样是小写 slug，自动去重和 trim

导入命令：

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry add ./my-skill
```

#### 方式 B：从来源安装（支持 Git/GitHub URL）

```bash
# 本地路径
cargo run -p skillmgr-cli -- --data-dir ./my-registry install ./my-skill

# Git 仓库 URL
cargo run -p skillmgr-cli -- --data-dir ./my-registry install https://github.com/user/repo
```

`install` 会将源文件快照保存到 `<data-dir>/packages/<id>/<version>/`，并记录上游元数据。

### 4. 发布技能版本

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry publish my-skill
```

`publish` 将 draft 包标记为 `published` 状态并创建不可变版本快照。已发布的包再次执行 publish 是幂等的。只有 `type = "skill"` 的包可发布。

### 5. 搜索已发布技能

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry search "rust coding"
```

搜索仅匹配 `published` 状态的包，忽略 draft。匹配范围：id、name、description、category、tags、compatibility、content。大小写不敏感。

### 6. 配置导出目标

```bash
# 设置 Codex 技能目录
cargo run -p skillmgr-cli -- --data-dir ./my-registry settings set-target codex ~/.codex/skills

# 设置 Claude 技能目录
cargo run -p skillmgr-cli -- --data-dir ./my-registry settings set-target claude ~/.claude/skills

# 清空目标
cargo run -p skillmgr-cli -- --data-dir ./my-registry settings clear-target codex

# 查看当前设置
cargo run -p skillmgr-cli -- --data-dir ./my-registry settings
```

### 7. 同步发布技能到导出目标

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry sync
```

Sync 将已发布的 skill 包的 `SKILL.md` 写入每个配置的导出目标目录（格式为 `<target>/<package-id>/SKILL.md`），并更新 `exports/sync-manifest.json` 追踪已管理文件。

重要行为：
- 未托管文件（目标目录中存在但不在 manifest 中的 `SKILL.md`）不会被覆盖，仅在 status 中计入 `unmanaged_conflict_count`。
- 已从 manifest 移除的旧托管文件会随 sync 自动清理。
- draft 和非 skill 类型的包会被跳过。

### 8. 采用已有本地技能文件

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry adopt
```

Adopt 扫描配置的导出目标目录中已有的 `SKILL.md` 文件，将其作为新包导入到 registry 中。

### 9. 启动 Web UI

```bash
# 先构建前端资源（首次或修改后）
cd web && npm run build && cd ..

# 启动服务
cargo run -p skillmgr-cli -- --data-dir ./my-registry serve

# 自定义地址
cargo run -p skillmgr-cli -- --data-dir ./my-registry serve --addr 127.0.0.1:3000
```

默认地址为 `127.0.0.1:8080`。浏览器打开后可见：

- **包列表与详情**：左侧包列表，右侧详情面板展示 name/version/type/scope/category/compatibility/tags/content。
- **Category 浏览**：列表上方提供 category 筛选芯片，点击按 category 过滤包列表。
- **Tag 浏览**：列表上方提供 tag 筛选芯片，可与 category 过滤叠加；点击 "All" 清除对应过滤。
- **发布与版本**：详情面板中 Publish 按钮发布 draft 包；Published Versions 列表支持版本回滚。
- **搜索**：Search 面板调用 `/api/search` 搜索已发布包。
- **安装**：Install 面板支持输入本地路径或 GitHub/Git URL 安装新包。
- **Sync 状态**：首屏 metrics 区域展示 sync manifest 是否存在、已管理文件数、未托管/冲突文件数。
- **导出目标配置**：Settings 面板设置 Codex/Claude 导出目录；支持自动发现候选路径。
- **Sync/Adopt 操作**：Sync 面板一键执行同步或采用。
- **项目声明检查**：Project Declaration 面板展示当前项目 `.skillmgr/config.toml` 的 pin 状态（missing pins、version mismatches、unpublished pins、conflicts）。

## 项目 Pin 配置

在项目根目录创建 `.skillmgr/config.toml`，声明项目依赖的技能版本：

```toml
[[packages]]
id = "my-skill"
version = "0.1.0"

[[packages]]
id = "another-skill"
version = "2.0.0"
```

检查 pin 状态的两种方式：
- **CLI**：暂无专用 project 命令，通过 `/api/project?root=<path>` API 查询
- **Web UI**：自动加载当前工作目录的项目配置并展示 pin 差异摘要

注意：如果某个 pin 指定了旧版本（如 `0.1.0`），而该版本曾有 published snapshot，则该 pin 视为有效（不是 missing、不是 mismatch）。

## Status 字段解释

| 字段 | 含义 |
|------|------|
| `initialized` | registry 数据库是否已初始化 |
| `data_dir` | 数据目录绝对路径 |
| `package_count` | registry 中包总数（含 draft 和 published） |
| `sync_manifest_exists` | `exports/sync-manifest.json` 是否存在 |
| `managed_file_count` | sync manifest 中已管理文件条目数 |
| `unmanaged_conflict_count` | 目标目录中存在但不在 manifest 中的 `SKILL.md` 文件数 |

当 `unmanaged_conflict_count > 0` 时，表示有目标目录下的技能文件未被 manifest 追踪。这些文件不会被 sync 覆盖，需要手动删除、移动到其他位置，或通过 adopt 导入 registry。

## 常用命令参考

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry init
cargo run -p skillmgr-cli -- --data-dir ./my-registry status
cargo run -p skillmgr-cli -- --data-dir ./my-registry list
cargo run -p skillmgr-cli -- --data-dir ./my-registry show my-skill
cargo run -p skillmgr-cli -- --data-dir ./my-registry add ./my-skill
cargo run -p skillmgr-cli -- --data-dir ./my-registry install ./my-skill
cargo run -p skillmgr-cli -- --data-dir ./my-registry install https://github.com/user/skill-repo
cargo run -p skillmgr-cli -- --data-dir ./my-registry publish my-skill
cargo run -p skillmgr-cli -- --data-dir ./my-registry search "query"
cargo run -p skillmgr-cli -- --data-dir ./my-registry settings set-target codex ~/.codex/skills
cargo run -p skillmgr-cli -- --data-dir ./my-registry settings clear-target claude
cargo run -p skillmgr-cli -- --data-dir ./my-registry sync
cargo run -p skillmgr-cli -- --data-dir ./my-registry adopt
cargo run -p skillmgr-cli -- --data-dir ./my-registry serve
cargo run -p skillmgr-cli -- --data-dir ./my-registry serve --addr 127.0.0.1:3000
```

## 限制与已知问题

- **搜索**：当前为 keyword-based 搜索（LIKE + FTS 混合），不支持语义搜索或向量相似度匹配。未来版本可能增强。
- **sync 安全边界**：sync 不会覆盖未托管的文件（unmanaged `SKILL.md`），但托管文件会被无条件覆盖为 canonical 内容。如果外部修改了托管文件，sync 会还原它。
- **MCP Server 支持**：`mcp-server` 类型的包可创建和保存元数据，但不可发布，搜索和列表可见。完整的 MCP 管理行为未实现。
- **版本历史**：每次 publish 会为对应版本保存一份 immutable snapshot（`package_versions` 表），可用于项目 pin 和 rollback。当前未实现完整的自动 upgrade/update 工作流或语义化版本管理策略。
- **权限与沙箱**：技能内容（`content.md`）作为纯文本存储和同步，不执行任意代码，不做内容审核。用户应自行审查来源可信度。
- **多目标一致性**：如果多个导出目标配置了不同路径，sync 会分别写入，manifest 按 target + path 追踪，不会自动跨目标同步。
