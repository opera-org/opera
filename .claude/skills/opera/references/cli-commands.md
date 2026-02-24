# CLI Commands

The Opera CLI (`opera`) is a Rust binary using `clap` for argument parsing. It reads
`~/.config/opera/opera.json` for valid project names, which allows disambiguation of
positional arguments (e.g., `opera my-app start` vs `opera ls`).

## CLI Parsing Strategy

The CLI uses a hybrid approach:
1. **Static subcommands**: `init`, `ls`, `afk`, `atk`, `project`
2. **Dynamic resolution**: `opera <project> ...` — the first positional arg is matched against
   known project names from `opera.json`. If it matches a project, subsequent args are parsed
   as project subcommands.

This is implemented in clap by first attempting to match static subcommands, then falling back
to treating the first arg as a project name.

## Command Reference

### `opera init`

Interactive setup wizard for first-time configuration.

```
opera init
```

**Flow** (grouped into sections with headers):
1. **Project** — root directory, project name, default branch
2. **tmux Windows** — confirm defaults (`claude, editor, shell`) or customize
3. **Environment** — `.env` files to copy into worktrees (optional)
4. **Claude** — permissions mode (`interactive` or `auto`)
5. Write `~/.config/opera/opera.json`
6. Print summary with next steps

**Socket command**: None (runs locally, starts daemons directly).

---

### `opera project init <name>`

Add a new project to Opera after initial setup.

```
opera project init my-new-app
```

**Args**:
- `name` (required): Project identifier (slug format: `[a-z0-9-]+`)

**Interactive prompts** (same sections as `opera init`):
- Project root directory, name, default branch
- tmux windows (confirm defaults or customize)
- `.env` file patterns
- Claude permissions mode

**Socket command**: `project:init` with collected config.

---

### `opera project remove <name>`

Remove a project and all its resources (tmux sockets, worktrees).

```
opera project remove my-app
opera project remove my-app -y
```

**Args**:
- `name` (required): Project name

**Options**:
- `-y, --yes`: Skip confirmation prompt

**Socket command**: `project:remove { name }`

**Side effects**: Kills tmux socket, removes worktrees (not main), notifies bot server.

---

### `opera <project> start`

Create or attach to a project's tmux environment.

```
opera my-app start
```

**Args**:
- `project` (positional): Must match a project name in `opera.json`

**Behavior**:
1. If tmux socket `opera-<project>` doesn't exist, create it with a session for the main branch
2. Create configured windows (default: claude, editor, shell) in the main session
3. If other worktrees/branches exist, create sessions for those too
4. Attach to the tmux socket

**Socket command**: `project:start { name }`

---

### `opera <project> branch <name>`

Create a new branch with a git worktree and tmux session.

```
opera my-app branch auth-refactor
```

**Args**:
- `project` (positional): Project name
- `name` (required): Branch name (slug format)

**Behavior**:
1. Create git worktree at `<parentDir>/<project>-<name>/`
2. Create git branch `<name>` (or use existing)
3. Copy `.env` files from main worktree per `envCopyPatterns`
4. Create tmux session `<name>` in project's socket
5. Create configured windows in the new session

**Socket command**: `branch:create { project, name }`

---

### `opera <project> <branch> start`

Attach to a branch's tmux session.

```
opera my-app auth-refactor start
```

**Args**:
- `project` (positional): Project name
- `branch` (positional): Branch name (must exist)

**Behavior**: Switches to or attaches to the branch's tmux session within the project's socket.

**Socket command**: `branch:start { project, name }`

---

### `opera <project> <branch> task <name>`

Create a new Claude Code task (tmux window) within a branch.

```
opera my-app auth-refactor task fix-login-bug
```

**Args**:
- `project` (positional): Project name
- `branch` (positional): Branch name
- `name` (required): Task name (slug format)

**Behavior**:
1. Create tmux window `<name>` in the branch's session
2. Set window directory to the branch's worktree path
3. Write `.claude/hooks.json` in the worktree (if not present)
4. Spawn Claude Code in the window (plan mode by default)

**Socket command**: `task:create { project, branch, name }`

---

### `opera <project> remove`

Remove a project's tmux environment and optionally its worktrees.

```
opera my-app remove
opera my-app remove -y
```

**Args**:
- `project` (positional): Project name

**Options**:
- `-y, --yes`: Skip confirmation

**Behavior**:
1. Confirm with user (lists active sessions/worktrees)
2. Kill tmux socket `opera-<project>`
3. Remove all worktrees (not main rootDir)
4. Update state

**Socket command**: `project:remove { name }`

---

### `opera <project> <branch> remove`

Remove a branch's tmux session and git worktree.

```
opera my-app auth-refactor remove
opera my-app auth-refactor remove -y
```

**Args**:
- `project` (positional): Project name
- `branch` (positional): Branch name

**Options**:
- `-y, --yes`: Skip confirmation

**Behavior**:
1. Check for uncommitted changes (abort if dirty, unless `--yes`)
2. Kill tmux session
3. Remove git worktree
4. Update state

**Socket command**: `branch:remove { project, name, force }`

---

### `opera <project> <branch> <task> remove`

Remove a task's Claude Code window.

```
opera my-app auth-refactor fix-login remove
opera my-app auth-refactor fix-login remove -y
```

**Args**:
- `project`, `branch`, `task` (positional)

**Options**:
- `-y, --yes`: Skip confirmation

**Behavior**:
1. Kill tmux window for the task
2. Update state

**Socket command**: `task:remove { project, branch, name }`

---

### `opera ls`

List all registered projects and their status.

```
opera ls
```

**Output**:
```
PROJECTS
  my-app        active   3 branches   ~/.dev/my-app
  side-project  stopped  1 branch     ~/.dev/side-project
```

**Socket command**: `project:list {}`

---

### `opera <project> branch ls`

List all branches in a project.

```
opera my-app branch ls
```

**Output**:
```
BRANCHES (my-app)
  main            active   2 tasks   ~/.dev/my-app
  auth-refactor   active   1 task    ~/.dev/my-app-auth-refactor
  fix-payments    stopped  0 tasks   ~/.dev/my-app-fix-payments
```

**Socket command**: `branch:list { project }`

---

### `opera <project> <branch> task ls`

List all tasks in a branch.

```
opera my-app auth-refactor task ls
```

**Output**:
```
TASKS (my-app / auth-refactor)
  fix-login   plan     window:3
  add-oauth   execute  window:4
```

**Socket command**: `task:list { project, branch }`

---

### `opera afk`

Enter AFK mode — sync projects to Telegram for remote development.

```
opera afk
```

**Behavior**:
1. For each project in config, send `project:create` to bot (returns deep link if not yet linked)
2. Sync existing non-default branches via `branch:created` (creates forum topics in linked groups)
3. Set AFK flag in state with timestamp
4. Print per-project status:
   - Linked projects: "linked" with branch sync count
   - Pending projects: deep link URL to click for group setup
   - Unreachable bot: error message (non-fatal)

**Socket command**: `afk:enter {}`

**Not yet implemented**: `-p` project scoping, tmux snapshot, executor auto-spawn, plan-only mode switch.

---

### `opera atk`

Exit AFK mode — clear AFK flag.

```
opera atk
```

**Behavior**:
1. Clear AFK flag from state
2. Persist state
3. Print "Back at keyboard" confirmation

**Socket command**: `atk:enter {}`

**Not yet implemented**: tmux state restore, executor cleanup.

## Exit Codes

| Code | Meaning |
|------|---------|
| 0 | Success |
| 1 | General error (bad args, unknown command) |
| 2 | Connection error (Opera Server not running) |
| 3 | Server error (command failed) |
