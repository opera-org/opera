import type { Bot } from "grammy";
import type { TaskManager } from "../../tasks/task-manager.ts";

export function registerPlanCommand(bot: Bot, taskManager: TaskManager): void {
	bot.command("plan", async (ctx) => {
		const topicId = ctx.message?.message_thread_id;
		if (!topicId) {
			return ctx.reply("This command must be used inside a task topic.");
		}

		const task = taskManager.getTaskByTopicId(topicId);
		if (!task) {
			return ctx.reply("No task found for this topic.");
		}

		if (!task.planOutput) {
			return ctx.reply("No plan available yet.");
		}

		await ctx.reply(task.planOutput, { parse_mode: "Markdown" });
	});
}
