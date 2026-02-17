# Opera — TODO

> **Important for Claude:** Do NOT start working on any of these items without explicit user confirmation. These are future tasks to be discussed and scoped before implementation. When a user asks to work on one, plan the approach first and get approval.

---

## 1. Pipeline interruption (escape key equivalent)

In CLI Claude Code, pressing Escape interrupts the current operation and returns control to the user. The TG bot needs an equivalent mechanism so users can stop a running pipeline at any point.

### What needs to happen

- Add an **interrupt action** in task topics (e.g. `/stop` command or an inline "Stop" button shown during active pipeline states like `planning`, `approved`, `executing`)
- The pipeline handler interface needs an `onInterrupt(task)` method
- The stub pipeline should simulate interruption (cancel the delay, return partial output)
- The real pipeline (future) will send SIGINT or Escape keystrokes to the Claude Code tmux pane
- After interruption, the task should land in a state where the user can type a new message to continue (ties into the iterative re-planning flow)

### Open questions

- Should interruption during `planning` vs `executing` behave differently? (Planning could discard, executing might want to preserve partial changes)
- Should there be a confirmation? ("Are you sure you want to stop?") Or immediate?
- What state should the task be in after interruption? A new `interrupted` state, or reuse `plan_ready`/`executed` depending on what was interrupted?

---

## 2. Topic deletion → branch removal sync (TG → Opera Server)

When a forum topic is deleted in Telegram, the corresponding branch/task should be cleaned up on the Opera Server side (worktree removed, tmux session killed). Currently the bot only syncs CLI → TG (via `branch:created`/`branch:removed` socket commands), not the reverse.

### What needs to happen

**Detection:** Telegram doesn't send a webhook/update when a forum topic is deleted by a user. Two approaches:

- **Polling approach:** Periodically check if known topic IDs still exist (e.g. try `getForumTopicIconStickers` or send a test message). If a topic 404s, treat it as deleted. Downside: API rate limits, delayed detection.
- **Bot API limitation workaround:** If a user deletes a topic, the bot gets no notification. We could instead:
  - Only allow topic deletion through the bot (`/cancel` → Delete Topic button), which already knows to clean up
  - Disable topic deletion in group permissions (only admins/bot can delete)
  - Add a `/sync` command that reconciles TG topics with known tasks, cleaning up orphans

**Notification to Opera Server:** Once deletion is detected:

- Bot sends a new command to the Opera Server socket (reverse direction): `branch:removed { projectName, branchName }`
- This requires the bot to connect to the Opera Server's socket (currently only the server connects to the bot)
- Alternative: the bot could expose a callback/webhook endpoint, or both sides could use a shared socket

**Opera Server cleanup:**

- Remove the git worktree (`git worktree remove`)
- Kill the tmux session for the branch
- Update state.json to remove the branch
- If Claude Code is running in the branch, stop it first

### Recommended approach

The simplest reliable path: only allow topic deletion through the bot's UI (the existing `/cancel` → Delete Topic flow and post-push Close & Delete). Document that manually deleting topics from TG will cause orphaned state. Add a `/sync` reconciliation command as a safety net for when things get out of sync. The reverse socket connection (bot → opera server) is needed regardless for future TG → CLI features, so implement that as a prerequisite.

---

## 3. Interactive prompts in TG (Claude Code's AskUserQuestion equivalent)

In CLI Claude Code, during planning the model sometimes presents the user with a choice: multiple approaches with descriptions, a freeform text option, and a cancel option. The TG bot needs to support this so the pipeline can ask the user questions mid-flow.

### What needs to happen

**Pipeline interface extension:**

- Add an `onPromptUser(task, question, options)` method to `PipelineHandler` (or a callback the pipeline can invoke)
- `question`: the question text
- `options`: array of `{ label, description }` choices
- The pipeline pauses and waits for the user's response before continuing

**TG UI:**

- Render the question as a message in the task topic
- Each option becomes an inline keyboard button (label as button text)
- Add a "Other" button that prompts for freeform text (user types a message, topic-router captures it)
- Add a "Cancel" button
- The task enters a new state like `awaiting_input` while waiting for the user's response

**Response routing:**

- Callback query handler captures button presses → resolves the pipeline's waiting promise with the selected option
- Topic-router captures freeform text when status is `awaiting_input` → resolves with the text
- The pipeline continues with the user's choice

**Real pipeline integration:**

- Claude Code CLI outputs these prompts in a structured format (likely via hooks or stdout parsing)
- The opera server relays them to the bot via a new socket command (e.g. `prompt:ask`)
- The bot presents the UI, captures the response, and sends it back (e.g. `prompt:answer`)
- The opera server relays the answer back to Claude Code (via tmux send-keys or stdin)

### Stub implementation

- Add `onPromptUser` to `StubPipelineHandler` that simulates a question during planning (e.g. "Which approach?" with 2-3 options)
- Capture the response and include it in the revised plan output
- This validates the full round-trip before real Claude Code integration

---

## Reference

- [Iterative re-planning](references/telegram-integration.md) — already implemented, tasks can be reopened from any state via freeform messages
- [Socket protocol](references/socket-protocol.md) — current bot socket commands
- [Architecture](references/architecture.md) — IPC between CLI, server, and bot
- [Claude integration](references/claude-integration.md) — Claude Code spawning, hooks, plan/execute modes
