import type { Bot } from "grammy";
import type { BranchManager } from "../../branches/branch-manager.ts";

export function registerPlanCommand(
	bot: Bot,
	branchManager: BranchManager,
): void {
	bot.command("plan", async (ctx) => {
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

		if (!task.planOutput) {
			return ctx.reply("No plan available yet.");
		}

		await ctx.reply(task.planOutput, { parse_mode: "Markdown" });
	});
}
