import type { Bot } from "grammy";
import type { TaskManager } from "../../tasks/task-manager.ts";
import { confirmCommitKeyboard } from "../keyboards.ts";

export function registerCommitCommand(
	bot: Bot,
	taskManager: TaskManager,
): void {
	bot.command("commit", async (ctx) => {
		const topicId = ctx.message?.message_thread_id;
		if (!topicId) {
			return ctx.reply("This command must be used inside a task topic.");
		}

		const task = taskManager.getTaskByTopicId(topicId);
		if (!task) {
			return ctx.reply("No task found for this topic.");
		}

		if (task.status !== "executed") {
			return ctx.reply(
				`Cannot commit — task status is \`${task.status}\`. Expected: executed.`,
				{ parse_mode: "Markdown" },
			);
		}

		const branch = task.branchName ?? `task/${task.taskName}`;
		const commitMsg = `task(${task.taskName}): ${task.prompt.slice(0, 72)}`;

		const summary = [
			"*Commit summary:*",
			"",
			`*Branch:* \`${branch}\``,
			`*Message:* \`${commitMsg}\``,
			"",
			"Proceed with commit?",
		].join("\n");

		await ctx.reply(summary, {
			parse_mode: "Markdown",
			reply_markup: confirmCommitKeyboard(task.id),
		});
	});
}
