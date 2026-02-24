import type { Bot } from "grammy";
import type { BranchManager } from "../../branches/branch-manager.ts";
import type { TaskManager } from "../../tasks/task-manager.ts";

const SLUG_REGEX = /^[a-z0-9][a-z0-9-]*[a-z0-9]$|^[a-z0-9]$/;

export function registerTaskCommand(
	bot: Bot,
	taskManager: TaskManager,
	branchManager: BranchManager,
): void {
	bot.command("task", async (ctx) => {
		const topicId = ctx.message?.message_thread_id;
		if (!topicId) {
			return ctx.reply(
				"Use /task inside a branch topic to create a task.\nUse /branch in the General topic to create a new branch.",
			);
		}

		const branch = branchManager.getBranchByTopicId(topicId);
		if (!branch) {
			return ctx.reply("No branch found for this topic.");
		}

		const text = ctx.message?.text ?? "";
		const match = text.match(/^\/task\s+(\S+)\s+(.+)$/s);

		if (!match) {
			return ctx.reply(
				"Usage: /task <name> <prompt>\n\nExample: /task add-tests Write unit tests for the auth module",
			);
		}

		const taskName = (match[1] as string).toLowerCase();
		const prompt = match[2] as string;

		// Validate task name
		if (!SLUG_REGEX.test(taskName)) {
			return ctx.reply(
				"Task name must be a slug (lowercase letters, numbers, hyphens). Examples: add-tests, fix-bug, refactor-api",
			);
		}

		// Check uniqueness within the branch
		const existingTasks = branchManager.getTasksForBranch(branch.id);
		if (existingTasks.some((t) => t.taskName === taskName)) {
			return ctx.reply(
				`Task "${taskName}" already exists in this branch. Choose a different name or /cancel the existing one.`,
			);
		}

		try {
			// Create task within the branch
			const task = await taskManager.createTask({
				taskName,
				prompt,
				chatId: branch.chatId,
				topicId: branch.topicId,
				projectId: branch.projectId,
				branchId: branch.id,
			});

			// Set as active task
			branchManager.setActiveTask(branch.id, task.id);

			await ctx.reply(
				`Task *${taskName}* created and set as active.\n\nPrompt: ${prompt}`,
				{
					parse_mode: "Markdown",
					message_thread_id: topicId,
				},
			);

			// Start planning
			await taskManager.startPlanning(task.id);
		} catch (err) {
			console.error("Failed to create task:", err);
			await ctx.reply(
				`Failed to create task: ${err instanceof Error ? err.message : "Unknown error"}`,
			);
		}
	});
}
