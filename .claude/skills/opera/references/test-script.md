# Manual Test Script — Opera TG Handler

## Prerequisites

1. Bot is created via BotFather and token is in `.env`
2. You have **two supergroups** with Forum Topics enabled (to test multi-group)
   - Create a group → Settings → Topics → Enable
   - Add the bot to both groups and make it an **admin** (needs "Manage Topics" permission)
3. Your Telegram user ID is in `TG_ALLOWED_USERS` in `.env`
4. Start the bot: `bun run dev`

---

## Test 1: Bot startup + auth

**Steps:**
1. Start the bot with `bun run dev`
2. Send `/start` in the General topic of Group A

**Expected:**
- Console: `Bot starting...` then `Bot started. Listening for updates...`
- Bot replies: "Welcome to Opera! Use /task <name> <prompt>..."

---

## Test 2: /help command

**Steps:**
1. Send `/help` in the General topic

**Expected:**
- Bot replies with grouped command list (General topic commands + task topic commands)

---

## Test 3: Auth — unauthorized user blocked

**Steps:**
1. Have someone NOT in `TG_ALLOWED_USERS` send `/help` or `/task`

**Expected:**
- Bot silently ignores the message (no reply)

---

## Test 4: Create a task (happy path)

**Steps:**
1. In the **General topic** of Group A, send:
   ```
   /task fix-auth Fix the authentication bug in the login handler
   ```

**Expected:**
- A new Forum Topic named `fix-auth` appears
- Inside the topic, bot sends: `Task *fix-auth* created.` with the prompt
- After ~1.5s, bot sends the stub plan with file list
- Plan message has 3 inline buttons: **Approve** | **Request Changes** | **Cancel Task**

---

## Test 5: /task context enforcement

**Steps:**
1. Go inside the `fix-auth` topic and send:
   ```
   /task another-task Do something
   ```

**Expected:**
- Bot replies: "Use /task in the General topic, not inside a task topic."

---

## Test 6: Duplicate task name rejected

**Steps:**
1. In the General topic, send:
   ```
   /task fix-auth Another prompt
   ```

**Expected:**
- Bot replies: `Task "fix-auth" already exists. Choose a different name or /cancel the existing one.`

---

## Test 7: Invalid task name rejected

**Steps:**
1. In the General topic, send:
   ```
   /task Fix_Auth Something
   ```

**Expected:**
- Bot replies with slug format requirements (lowercase, hyphens, numbers)

---

## Test 8: /status in General topic

**Steps:**
1. In the General topic, send `/status`

**Expected:**
- Bot lists active tasks: `fix-auth — plan_ready`

---

## Test 9: /status context enforcement

**Steps:**
1. Inside the `fix-auth` topic, send `/status`

**Expected:**
- Bot replies: "Use /status in the General topic."

---

## Test 10: /plan — view plan output

**Steps:**
1. Inside the `fix-auth` topic, send `/plan`

**Expected:**
- Bot re-displays the stub plan output

---

## Test 11: Request Changes flow

**Steps:**
1. In the `fix-auth` topic, click **Request Changes** on the plan message
2. Bot says "Send your change requests as a message in this topic."
3. Type a regular message (not a command): `Please also add rate limiting`

**Expected:**
- Inline buttons are removed from the plan message
- After your feedback message, bot says: `Received feedback: "Please also add rate limiting"` + "Re-planning..."
- After ~1.5s, bot sends a revised plan with the Approve/Changes/Cancel buttons again

---

## Test 12: Cancel via button (keep or delete topic)

**Steps:**
1. Create a throwaway task: `/task test-cancel Just testing cancel`
2. Wait for the plan to appear
3. Click **Cancel Task** on the plan message

**Expected:**
- Bot says "Task cancelled. Delete this topic?" with **Keep Topic** | **Delete Topic** buttons
- Click **Keep Topic** → topic stays, buttons removed. User can type to reopen the task.
- Or click **Delete Topic** → topic is deleted from the group
- `/status` in General no longer shows `test-cancel` as active

---

## Test 13: Approve → Execute → Auto-prompted stage/commit/push chain

This tests the full happy path through the auto-prompted chain.

**Steps:**
1. In the `fix-auth` topic, click **Approve** on the plan
2. Bot says "Executing plan..."
3. After ~2s, bot sends execution output
4. Bot automatically shows changed files + asks "Stage all changed files?" with **Yes, stage all** | **No, I'll handle it**
5. Click **Yes, stage all**
6. Bot shows staged changes, then auto-prompts: "Commit summary" with branch + message + **Yes, commit** | **No, I'll handle it**
7. Click **Yes, commit**
8. Bot shows commit result, then auto-prompts: "Push summary" with branch + remote + **Yes, push** | **No, I'll handle it**
9. Click **Yes, push**
10. Bot says "Pushed successfully" + shows **Close Topic** | **Close & Delete Topic**
11. Click **Close & Delete Topic**

**Expected at each step:**
- (Step 2) Toast: "Approved! Starting execution..."
- (Step 3) Execution output with diff summary
- (Step 4) File list + stage confirmation keyboard
- (Step 5) Staged files listing
- (Step 6) Commit summary with branch `task/fix-auth` and message
- (Step 7) Stub commit confirmation
- (Step 8) Push summary with branch + remote `origin`
- (Step 9) Stub push confirmation
- (Step 10) Post-push keyboard
- (Step 11) Topic is deleted from the group

---

## Test 14: "No" at stage → manual mode

**Steps:**
1. Create a new task: `/task test-manual Test manual flow`
2. Wait for plan, click **Approve**, wait for execution
3. When "Stage all changed files?" appears, click **No, I'll handle it**

**Expected:**
- Toast: "OK. Use /stage, /commit, /push when ready."
- Buttons are removed
- You are now in manual mode — use commands below

---

## Test 15: Manual /stage → /commit → /push

(Continuing from Test 14)

**Steps:**
1. In the `test-manual` topic, send `/stage`
2. Bot shows changed files + **Yes, stage all** | **No, I'll handle it**
3. Click **Yes, stage all**
4. Send `/commit`
5. Bot shows commit summary + **Yes, commit** | **No, I'll handle it**
6. Click **Yes, commit**
7. Send `/push`
8. Bot shows push summary + **Yes, push** | **No, I'll handle it**
9. Click **Yes, push**
10. Click **Close Topic** (not delete, to test close-only)

**Expected:**
- Each command shows its confirmation before executing
- After push, topic is closed but not deleted (still visible but archived)

---

## Test 16: /output — view execution output

**Steps:**
1. Create + approve another task, wait for execution
2. Send `/output` in that topic

**Expected:**
- Bot re-displays the execution output

---

## Test 17: /gdiff — view diff

**Steps:**
1. In a topic where execution has completed, send `/gdiff`

**Expected:**
- Bot shows the stub diff output with the unified diff format

---

## Test 18: /files — view changed files

**Steps:**
1. In a topic where execution has completed, send `/files`

**Expected:**
- Bot shows list of changed files with insertions/deletions

---

## Test 19: Commands rejected in wrong state

**Steps:**
1. Create a new task, but DON'T approve yet (status = `plan_ready`)
2. Send `/stage` in that topic
3. Send `/commit` in that topic
4. Send `/push` in that topic
5. Send `/gdiff` in that topic
6. Send `/files` in that topic

**Expected:**
- Each command replies with: "Cannot [action] — task status is `plan_ready`. [Expected status]."

---

## Test 20: /cancel command (inside topic)

**Steps:**
1. Create a new task: `/task test-cmd-cancel Testing command cancel`
2. Wait for the plan
3. Send `/cancel` in the topic (not the button, the command)

**Expected:**
- Bot says "Task cancelled. Delete this topic?" with **Keep Topic** | **Delete Topic** buttons
- Click **Delete Topic** → topic is deleted
- Or click **Keep Topic** → topic stays, user can type to reopen

---

## Test 21: Multi-group isolation

**Steps:**
1. In **Group A** General topic: `/task group-a-task Fix something in group A`
2. In **Group B** General topic: `/task group-b-task Fix something in group B`
3. In **Group A**: send `/status`
4. In **Group B**: send `/status`

**Expected:**
- Each group creates its own forum topic
- `/status` in Group A shows `group-a-task` (and any other Group A tasks)
- `/status` in Group B shows `group-b-task` (and any other Group B tasks)
- Tasks in one group don't appear in the other (note: /status currently shows ALL active tasks globally — task isolation by group is display-only in the stub; the topics themselves are properly isolated)

---

## Test 22: Persistence across restarts

**Steps:**
1. Create a task, approve it, let execution complete (status = `executed`)
2. Stop the bot (Ctrl+C)
3. Check `data/tasks.json` exists and contains your task
4. Restart the bot: `bun run dev`
5. Send `/status` in the General topic

**Expected:**
- Task still appears in status with the correct state
- You can continue the stage/commit/push flow from where you left off

---

## Test 23: /task with no arguments

**Steps:**
1. In General topic, send just `/task`

**Expected:**
- Bot replies with usage: "Usage: /task <name> <prompt>"

---

## Test 24: Debug logging

**Steps:**
1. Set `LOG_LEVEL=debug` in `.env`
2. Start bot, send any message

**Expected:**
- Console logs: `[debug] chat_id=... thread=... from=...`

---

## Cleanup

After testing, you can:
- Delete test groups
- Remove `data/tasks.json` to reset task state
- Set `LOG_LEVEL=info` in `.env` for production
