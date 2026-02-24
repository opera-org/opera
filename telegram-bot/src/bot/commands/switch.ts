import type { Bot } from "grammy";
import type { BranchManager } from "../../branches/branch-manager.ts";

export function registerSwitchCommand(
	bot: Bot,
	branchManager: BranchManager,
): void {
	bot.command("switch", async (ctx) => {
		const topicId = ctx.message?.message_thread_id;
		if (!topicId) {
			return ctx.reply("This command must be used inside a branch topic.");
		}

		const branch = branchManager.getBranchByTopicId(topicId);
		if (!branch) {
			return ctx.reply("No branch found for this topic.");
		}

		const text = ctx.message?.text ?? "";
		const match = text.match(/^\/switch\s+(\d+)$/);
		if (!match) {
			return ctx.reply(
				"Usage: /switch <number>\n\nUse /tasks to see the list.",
			);
		}

		const index = Number.parseInt(match[1] as string, 10) - 1; // 1-indexed → 0-indexed

		const tasks = branchManager.getTasksForBranch(branch.id);
		if (tasks.length === 0) {
			return ctx.reply("No tasks to switch to.");
		}

		if (index < 0 || index >= tasks.length) {
			return ctx.reply(
				`Invalid number. Use /tasks to see the list (1–${tasks.length}).`,
			);
		}

		const target = tasks[index] as (typeof tasks)[number];
		branchManager.setActiveTask(branch.id, target.id);

		await ctx.reply(
			`Switched to task *${target.taskName}* (${target.status})`,
			{
				parse_mode: "Markdown",
				message_thread_id: topicId,
			},
		);
	});
}
