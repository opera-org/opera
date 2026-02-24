import type { Bot } from "grammy";
import type { BranchManager } from "../../branches/branch-manager.ts";
import type { TaskManager } from "../../tasks/task-manager.ts";

export function registerFilesCommand(
	bot: Bot,
	branchManager: BranchManager,
	taskManager: TaskManager,
): void {
	bot.command("files", async (ctx) => {
		const topicId = ctx.message?.message_thread_id;
		if (!topicId) {
			return ctx.reply("This command must be used inside a branch topic.");
		}

		const task = branchManager.getActiveTaskForTopic(topicId);
		if (!task) {
			return ctx.reply(
				"No active task. Use /task <name> <prompt> to create one.",
			);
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
