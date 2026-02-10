import type { Bot } from "grammy";
import type { ProjectManager } from "../../projects/project-manager.ts";
import type { TaskManager } from "../../tasks/task-manager.ts";

const SLUG_REGEX = /^[a-z0-9][a-z0-9-]*[a-z0-9]$|^[a-z0-9]$/;

export function registerTaskCommand(
	bot: Bot,
	taskManager: TaskManager,
	projectManager: ProjectManager,
): void {
	bot.command("task", async (ctx) => {
		if (ctx.chat?.type === "private") {
			return ctx.reply("Use /task in a project group, not in DMs.");
		}

		if (ctx.message?.message_thread_id) {
			return ctx.reply(
				"Use /task in the General topic, not inside a task topic.",
			);
		}

		const text = ctx.message?.text ?? "";
		const match = text.match(/^\/task\s+(\S+)\s+(.+)$/s);

		if (!match) {
			return ctx.reply(
				"Usage: /task <name> <prompt>\n\nExample: /task fix-auth Fix the authentication bug in login.ts",
			);
		}

		const taskName = (match[1] as string).toLowerCase();
		const prompt = match[2] as string;

		// Validate task name
		if (!SLUG_REGEX.test(taskName)) {
			return ctx.reply(
				"Task name must be a slug (lowercase letters, numbers, hyphens). Examples: fix-auth, add-login, bug-123",
			);
		}

		// Check uniqueness
		if (taskManager.getTaskByName(taskName)) {
			return ctx.reply(
				`Task "${taskName}" already exists. Choose a different name or /cancel the existing one.`,
			);
		}

		const chatId = ctx.chat.id;

		// Optionally associate with project if group is linked
		const project = projectManager.getProjectByChatId(chatId);

		try {
			// Create forum topic
			const topic = await ctx.api.createForumTopic(chatId, taskName);
			const topicId = topic.message_thread_id;

			// Register task
			const task = await taskManager.createTask({
				taskName,
				prompt,
				chatId,
				topicId,
				projectId: project?.id,
			});

			// Confirm in the new topic
			await ctx.api.sendMessage(
				chatId,
				`Task *${taskName}* created.\n\nPrompt: ${prompt}`,
				{
					message_thread_id: topicId,
					parse_mode: "Markdown",
				},
			);

			// Start planning (pipeline stub will send mock output)
			await taskManager.startPlanning(task.id);
		} catch (err) {
			console.error("Failed to create task:", err);
			await ctx.reply(
				`Failed to create task: ${err instanceof Error ? err.message : "Unknown error"}`,
			);
		}
	});
}
