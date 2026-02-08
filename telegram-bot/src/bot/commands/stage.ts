import type { Bot } from "grammy";
import type { TaskManager } from "../../tasks/task-manager.ts";
import { confirmStageKeyboard } from "../keyboards.ts";

export function registerStageCommand(bot: Bot, taskManager: TaskManager): void {
	bot.command("stage", async (ctx) => {
		const topicId = ctx.message?.message_thread_id;
		if (!topicId) {
			return ctx.reply("This command must be used inside a task topic.");
		}

		const task = taskManager.getTaskByTopicId(topicId);
		if (!task) {
			return ctx.reply("No task found for this topic.");
		}

		if (!["executed", "committed"].includes(task.status)) {
			return ctx.reply(
				`Cannot stage — task status is \`${task.status}\`. Changes must be executed first.`,
				{ parse_mode: "Markdown" },
			);
		}

		// Show changed files and ask for confirmation
		await taskManager.files(task.id);
		await ctx.reply("Stage all changed files?", {
			reply_markup: confirmStageKeyboard(task.id),
		});
	});
}
