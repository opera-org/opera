import type { Bot } from "grammy";
import type { BranchManager } from "../../branches/branch-manager.ts";

export function registerOutputCommand(
	bot: Bot,
	branchManager: BranchManager,
): void {
	bot.command("output", async (ctx) => {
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

		if (!task.executionOutput) {
			return ctx.reply("No execution output available yet.");
		}

		await ctx.reply(task.executionOutput, { parse_mode: "Markdown" });
	});
}
