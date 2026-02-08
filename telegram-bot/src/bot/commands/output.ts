import type { Bot } from "grammy";
import type { TaskManager } from "../../tasks/task-manager.ts";

export function registerOutputCommand(
	bot: Bot,
	taskManager: TaskManager,
): void {
	bot.command("output", async (ctx) => {
		const topicId = ctx.message?.message_thread_id;
		if (!topicId) {
			return ctx.reply("This command must be used inside a task topic.");
		}

		const task = taskManager.getTaskByTopicId(topicId);
		if (!task) {
			return ctx.reply("No task found for this topic.");
		}

		if (!task.executionOutput) {
			return ctx.reply("No execution output available yet.");
		}

		await ctx.reply(task.executionOutput, { parse_mode: "Markdown" });
	});
}
