# AFK/ATK Mode

AFK (Away From Keyboard) mode enables remote development via Telegram. ATK (At The Keyboard)
restores local state.

## State Machine

```
              opera afk            opera atk
LOCAL MODE ──────────────▶ AFK MODE ──────────────▶ LOCAL MODE
    │                        │
    │                        ├── TG bot is primary interface
    │                        ├── Executor Claude per project
    │                        └── Other sessions in plan mode
    │
    ├── tmux is primary interface
    ├── Claude in any mode
    └── TG optional
```

## AFK Entry Flow

Triggered by `opera afk [--project <name>]...`

### Step 1: Snapshot tmux State

For each project (or scoped projects):

```rust
let snapshot = TmuxSessionSnapshot {
    project: project.name.clone(),
    socket: format!("opera-{}", project.name),
    sessions: list_sessions(&project.name)?,
    active_windows: get_active_windows(&project.name)?,
};
```

Save to `state.json` as `afk_state`.

### Step 2: Sync to Telegram

For each project with a configured `telegramChatId`:

1. Send `project:sync` to bot server — ensures project exists in bot
2. For each active branch:
   - Send `branch:sync` to bot server — creates/updates forum topic
   - Include branch status, active tasks, recent output

### Step 3: Spin Up Executors

For each project entering AFK:

1. Create a tmux window called `executor` in the main session
2. Spawn Claude Code in execute mode with context about active tasks
3. This executor handles TG-approved tasks

```rust
fn create_afk_executor(project: &str, root_dir: &Path) -> Result<()> {
    // Create executor window
    tmux(project)
        .args(["new-window", "-t", "main", "-n", "executor", "-c"])
        .arg(root_dir)
        .status()?;

    // Spawn Claude in execute mode
    let target = "main:executor";
    tmux(project)
        .args(["send-keys", "-t", target, "claude --dangerously-skip-permissions", "Enter"])
        .status()?;

    Ok(())
}
```

### Step 4: Manage Existing Sessions

For non-executor Claude sessions:
- Switch to plan mode (read-only)
- Or suspend/pause them
- The executor is the only active writer

### Step 5: Confirm

Print summary:
```
AFK mode activated for: my-app, side-project

Telegram groups:
  my-app: https://t.me/c/2345678901
  side-project: https://t.me/c/3456789012

Active executors: 2
Use 'opera atk' to return to local mode.
```

## ATK Entry Flow

Triggered by `opera atk`

### Step 1: Restore tmux Snapshot

```rust
fn restore_tmux(snapshot: &AfkSnapshot) -> Result<()> {
    for session_snap in &snapshot.tmux_sessions {
        let project = &session_snap.project;

        // Verify socket still exists
        if !socket_exists(project) {
            // Recreate from scratch if needed
            continue;
        }

        // Kill executor window
        let _ = tmux(project)
            .args(["kill-window", "-t", "main:executor"])
            .status();

        // Restore active windows
        for (session, window) in &session_snap.active_windows {
            let _ = tmux(project)
                .args(["select-window", "-t", &format!("{}:{}", session, window)])
                .status();
        }
    }
    Ok(())
}
```

### Step 2: Disconnect TG Sync

- Stop sending status updates to bot server
- Optionally close/archive TG topics

### Step 3: Resume Local

- Resume suspended Claude sessions
- Clear `afk_state` from state.json
- Print confirmation

## Edge Cases

### Task Completion During AFK

If the executor completes a task while the user is AFK:
1. Executor notifies Opera Server via hook
2. Opera Server sends `notify:complete` to bot server
3. Bot posts completion message in forum topic
4. User can `/approve`, `/commit`, `/push` from TG
5. When user returns (ATK), state reflects completed tasks

### Bot Server Unreachable

If the bot server is down when entering AFK:
1. Opera Server logs warning
2. AFK proceeds locally (snapshots saved, executor created)
3. TG sync is skipped
4. User is warned: "TG sync failed — bot server unreachable"

### Scoped AFK

`opera afk -p my-app` only affects the `my-app` project:
- Other projects continue in local mode
- Snapshot only includes scoped projects
- ATK restores only scoped projects

Multiple projects: `opera afk -p my-app -p side-project`

### Nested AFK

If already in AFK and `opera afk` is called again:
- If same scope: no-op, print current AFK status
- If different scope: extend AFK to include new projects
- Never shrink scope — use `opera atk` first, then re-enter with new scope

## TG Bot Role in AFK

During AFK mode, the Telegram bot is the primary interface:

1. **View plans**: `/plan` in a branch topic shows Claude's latest plan
2. **Approve**: Inline keyboard "Approve" triggers executor
3. **Request changes**: Type feedback in topic → captured by topic-router middleware
4. **View output**: `/output` shows execution results
5. **Commit/push**: `/commit` and `/push` trigger git operations
6. **Status**: `/status` in General topic shows all active branches

The approval flow in TG follows the existing state machine:
```
plan_ready → approved → executing → executed → committed → pushed
```
