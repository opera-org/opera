import type { Bot } from "grammy";
import type { TaskManager } from "../../tasks/task-manager.ts";

export function registerFilesCommand(bot: Bot, taskManager: TaskManager): void {
	bot.command("files", async (ctx) => {
		const topicId = ctx.message?.message_thread_id;
		if (!topicId) {
			return ctx.reply("This command must be used inside a task topic.");
		}

		const task = taskManager.getTaskByTopicId(topicId);
		if (!task) {
			return ctx.reply("No task found for this topic.");
		}

		const validStatuses = ["executed", "committed", "pushed"];
		if (!validStatuses.includes(task.status)) {
			return ctx.reply(
				`Cannot list files — task status is \`${task.status}\`. Changes must be executed first.`,
				{ parse_mode: "Markdown" },
			);
		}

		await taskManager.files(task.id);
	});
}
