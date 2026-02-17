import type { Bot } from "grammy";
import type { TaskManager } from "../../tasks/task-manager.ts";
import { postCancelKeyboard } from "../keyboards.ts";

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

		await taskManager.cancel(task.id);
		await ctx.reply("Task cancelled. Delete this topic?", {
			reply_markup: postCancelKeyboard(task.id),
		});
	});
}
