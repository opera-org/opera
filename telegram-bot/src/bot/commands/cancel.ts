import type { Bot } from "grammy";
import type { TaskManager } from "../../tasks/task-manager.ts";

export function registerCancelCommand(
	bot: Bot,
	taskManager: TaskManager,
): void {
	bot.command("cancel", async (ctx) => {
		const topicId = ctx.message?.message_thread_id;
		if (!topicId) {
			return ctx.reply("This command must be used inside a task topic.");
		}

		const task = taskManager.getTaskByTopicId(topicId);
		if (!task) {
			return ctx.reply("No task found for this topic.");
		}

		if (["pushed", "cancelled"].includes(task.status)) {
			return ctx.reply("Task is already finished.");
		}

		await ctx.reply("Cancelling task and deleting topic...");
		await taskManager.cancel(task.id);

		try {
			await ctx.api.deleteForumTopic(task.chatId, task.topicId);
		} catch {
			try {
				await ctx.api.closeForumTopic(task.chatId, task.topicId);
			} catch {
				// Already gone
			}
		}
	});
}
