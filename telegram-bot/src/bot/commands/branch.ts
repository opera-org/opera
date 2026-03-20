import type { Bot } from "grammy";
import type { BranchManager } from "../../branches/branch-manager.ts";
import type { ProjectManager } from "../../projects/project-manager.ts";
import type { OperaClient } from "../../socket/opera-client.ts";
import type { TaskManager } from "../../tasks/task-manager.ts";

const SLUG_REGEX = /^[a-z0-9][a-z0-9-]*[a-z0-9]$|^[a-z0-9]$/;

export function registerBranchCommand(
	bot: Bot,
	branchManager: BranchManager,
	taskManager: TaskManager,
	projectManager: ProjectManager,
	operaClient: OperaClient,
): void {
	bot.command("branch", async (ctx) => {
		if (ctx.chat?.type === "private") {
			return ctx.reply("Use /branch in a project group, not in DMs.");
		}

		if (ctx.message?.message_thread_id) {
			return ctx.reply(
				"Use /branch in the General topic, not inside a branch topic.",
			);
		}

		const text = ctx.message?.text ?? "";
		const match = text.match(/^\/branch\s+(\S+)(?:\s+(.+))?$/s);

		if (!match) {
			return ctx.reply(
				"Usage: /branch <name> [prompt]\n\nExample: /branch fix-auth Fix the authentication bug in login.ts",
			);
		}

		const branchName = (match[1] as string).toLowerCase();
		const prompt = match[2] as string | undefined;

		// Validate branch name
		if (!SLUG_REGEX.test(branchName)) {
			return ctx.reply(
				"Branch name must be a slug (lowercase letters, numbers, hyphens). Examples: fix-auth, add-login, bug-123",
			);
		}

		const chatId = ctx.chat.id;

		// Check uniqueness within the project's group
		const existing = branchManager.getBranchByName(branchName);
		if (existing && existing.chatId === chatId) {
			return ctx.reply(
				`Branch "${branchName}" already exists. Choose a different name.`,
			);
		}

		// Optionally associate with project if group is linked
		const project = projectManager.getProjectByChatId(chatId);

		try {
			// Create forum topic
			const topic = await ctx.api.createForumTopic(chatId, branchName);
			const topicId = topic.message_thread_id;

			// Register branch in bot state FIRST (so the server's branch:created
			// echo is a no-op — handleBranchCreated skips if branch already exists)
			const branch = branchManager.createBranch({
				branchName,
				chatId,
				topicId,
				projectId: project?.id,
			});

			// Create branch on opera server (worktree + tmux) if project is linked
			if (project) {
				const result = await operaClient.branchCreate({
					project: project.projectName,
					branch: branchName,
				});
				if (!result.ok) {
					console.warn(
						`[opera] branchCreate failed for ${project.projectName}/${branchName}: ${result.error}`,
					);
					// Continue anyway — TG branch still gets created (graceful degradation)
				}
			}

			if (prompt) {
				// Create initial task with the prompt and start planning
				const task = await taskManager.createTask({
					taskName: branchName,
					prompt,
					chatId,
					topicId,
					projectId: project?.id,
					branchId: branch.id,
				});

				// Set as active task
				branchManager.setActiveTask(branch.id, task.id);

				await ctx.api.sendMessage(
					chatId,
					`Branch *${branchName}* created.\n\nPrompt: ${prompt}\n\n_After execution, send messages to continue directly. Use /plan <msg> to re-enter plan mode._`,
					{
						message_thread_id: topicId,
						parse_mode: "Markdown",
					},
				);

				// Start planning
				await taskManager.startPlanning(task.id);
			} else {
				// No prompt — topic waits for user to send a message or /task
				await ctx.api.sendMessage(
					chatId,
					`Branch *${branchName}* created.\n\nSend a message here to start planning, or use /task <name> <prompt> to create a task.`,
					{
						message_thread_id: topicId,
						parse_mode: "Markdown",
					},
				);
			}
		} catch (err) {
			console.error("Failed to create branch:", err);
			await ctx.reply(
				`Failed to create branch: ${err instanceof Error ? err.message : "Unknown error"}`,
			);
		}
	});
}
