import type { Bot } from "grammy";
import type { BranchManager } from "../../branches/branch-manager.ts";
import { generateCommitMessage } from "../formatting.ts";
import { confirmCommitKeyboard } from "../keyboards.ts";

export function registerCommitCommand(
	bot: Bot,
	branchManager: BranchManager,
): void {
	bot.command("commit", async (ctx) => {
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

		if (task.status !== "executed") {
			return ctx.reply(
				`Cannot commit — task status is \`${task.status}\`. Expected: executed.`,
				{ parse_mode: "Markdown" },
			);
		}

		const branch = task.branchName ?? `task/${task.taskName}`;
		const commitMsg = generateCommitMessage(task.prompt);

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
