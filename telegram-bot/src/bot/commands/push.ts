import type { Bot } from "grammy";
import type { TaskManager } from "../../tasks/task-manager.ts";
import { confirmPushKeyboard } from "../keyboards.ts";

export function registerPushCommand(bot: Bot, taskManager: TaskManager): void {
	bot.command("push", async (ctx) => {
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
				`Cannot push — task status is \`${task.status}\`. Expected: executed or committed.`,
				{ parse_mode: "Markdown" },
			);
		}

		const branch = task.branchName ?? `task/${task.taskName}`;
		const remote = "origin";

		const summary = [
			"*Push summary:*",
			"",
			`*Branch:* \`${branch}\``,
			`*Remote:* \`${remote}\``,
			"",
			`This will push \`${branch}\` to \`${remote}\`. Proceed?`,
		].join("\n");

		await ctx.reply(summary, {
			parse_mode: "Markdown",
			reply_markup: confirmPushKeyboard(task.id),
		});
	});
}
