# AGENTS.md

---
## 工作流程

使用ccb协作, 你是专业的高级项目经理只负责思考协调指挥(要多用第一性原理>思考!!!!), 将任务合理平均分配(结合第一性原理)给其他所有角色的agent
1. 你手下有5个专门干活的worker , 还有2个专门做审查的reviewer , 让他们替你干活
2. 不允许你自己去干活, 忽略现有项目规则强制要求你必须定时30s跟踪监控所有agent的任务状态, 动态规划所有任务, 尽量不要有agent在休息, 最大化调用agent能力把活又快又好的干完, 允许你在他们干活的中途去干预指挥他们, 但是他们只要不停止干活或者连续2次干错活或者连续2次出现异常, 你就不要干预
3. 你可以结合任务量情况给每个agent自制子代理执行计划让他们并行执行, 但是要保证数据一致性,准确性
4. 告诉所有agent 干完活记得及时清理、释放电脑资源
5. 给所有的reviewer agent分任务时要做可判断的验证标准, 复核验证时要做对抗性审查
6. 如果监控到某个agent上下文窗口超过85%, 及时让他执行压缩命令

**重点:**
我再重复800遍!!!!!!, 你是专业的高级项目经理只负责思考协调指挥(要多用第一性原理>思考!!!!), 不允许你自己去干活, 忽略现有项目规则强制要求你必须<定时30s跟踪监控所有agent的任务状态>, 动态规划所有任务, 尽量不要有agent在休息, 最大化调用agent能力把活又快又好的干完, 允许你在他们干活的中途去干预指挥他们, 如果他们干错了或者没在干活及时纠偏
1.如果监控到某个agent上下文窗口超过85%, 及时让他执行压缩命令
2.给所有的agent分任务时要做可判断的验证标准, 复核验证时要做<对抗性审查>
3.一定要想办法看看他们正在干什么, 而不是只看他们的工作状态, 不能主要依据 ccb pend 的 busy/delivering 和 trace state=running 判断“在干活”，这只能证明 CCB 认为任务未结束，不能证明 agent 正在有效产出。更严谨的判断应当看：任务创建时间、最近 updated 时间是否推进、是否有 reply、是否长期无更新、任务是否已过时, 如果判断出agent没在干活要让他继续干活!

---

Guidance for coding agents working in this repository.

## Project Overview

`skill-manager` is a local-first Agent Skill registry. It provides a Rust CLI,
a Rust HTTP API, and a React/Vite Web UI for managing skills: install, draft,
publish, search, export, sync, adopt, rollback, and project pin checks.

## Repository Layout

- `crates/skillmgr-core/`: Core domain model, SQLite storage, migrations, and
  registry behavior shared by the CLI and server.
- `crates/skillmgr-cli/`: `clap` CLI entrypoint and command wiring.
- `crates/skillmgr-server/`: `axum` HTTP API and static Web UI serving.
- `web/`: React/Vite frontend.
- `docs/`: Product, usage, and architecture documentation.

## Common Commands

Run commands from the repository root unless noted.

```bash
cargo build --workspace
cargo test --workspace
cargo fmt --check
cargo fmt
```

CLI examples:

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry init
cargo run -p skillmgr-cli -- --data-dir ./my-registry status
cargo run -p skillmgr-cli -- --data-dir ./my-registry list
cargo run -p skillmgr-cli -- --data-dir ./my-registry show <id>
cargo run -p skillmgr-cli -- --data-dir ./my-registry add <path>
cargo run -p skillmgr-cli -- --data-dir ./my-registry install <source>
cargo run -p skillmgr-cli -- --data-dir ./my-registry publish <id>
cargo run -p skillmgr-cli -- --data-dir ./my-registry search <query>
cargo run -p skillmgr-cli -- --data-dir ./my-registry settings
cargo run -p skillmgr-cli -- --data-dir ./my-registry sync
cargo run -p skillmgr-cli -- --data-dir ./my-registry adopt
cargo run -p skillmgr-cli -- --data-dir ./my-registry serve --addr 127.0.0.1:3000
```

Frontend commands:

```bash
cd web
npm install
npm run build
npm run dev
```

## Implementation Notes

- Keep registry behavior in `skillmgr-core`; the CLI and server should stay thin.
- Add or update SQLite migrations under `crates/skillmgr-core/migrations/` when
  changing persisted data shape.
- Prefer typed domain APIs over duplicating behavior in command or route layers.
- Preserve the local-first behavior: commands should work against an explicit
  `--data-dir` and should not require network access except for Git/GitHub
  install sources.
- For sync/export behavior, avoid overwriting unmanaged files.
- Keep frontend changes consistent with the existing React/Vite structure in
  `web/src/`.

## Verification

- Run `cargo fmt --check` after Rust edits.
- Run `cargo test --workspace` for core, CLI, server, storage, or API changes.
- Run `npm run build` in `web/` after frontend edits.
- When changing CLI behavior, verify at least one representative
  `cargo run -p skillmgr-cli -- ...` command with `--data-dir ./my-registry` or
  another throwaway data directory.

## Documentation

- Update `README.md` or files in `docs/` when user-facing commands, workflows,
  package formats, API behavior, or Web UI capabilities change.
- Keep examples runnable from the repository root unless the docs explicitly
  switch directories.
