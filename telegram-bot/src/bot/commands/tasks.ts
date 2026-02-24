import type { Bot } from "grammy";
import type { BranchManager } from "../../branches/branch-manager.ts";

export function registerTasksCommand(
	bot: Bot,
	branchManager: BranchManager,
): void {
	bot.command("tasks", async (ctx) => {
		const topicId = ctx.message?.message_thread_id;
		if (!topicId) {
			return ctx.reply("This command must be used inside a branch topic.");
		}

		const branch = branchManager.getBranchByTopicId(topicId);
		if (!branch) {
			return ctx.reply("No branch found for this topic.");
		}

		const tasks = branchManager.getTasksForBranch(branch.id);
		if (tasks.length === 0) {
			return ctx.reply(
				"No tasks yet. Use /task <name> <prompt> to create one.",
			);
		}

		const lines = [`Tasks for <b>${branch.branchName}</b>:`, ""];
		for (let i = 0; i < tasks.length; i++) {
			const task = tasks[i] as (typeof tasks)[number];
			const active =
				task.id === branch.activeTaskId ? " <b>[active]</b>" : "";
			lines.push(
				`${i + 1}. <code>${task.taskName}</code>${active} — ${task.status}`,
			);
		}

		await ctx.reply(lines.join("\n"), {
			parse_mode: "HTML",
			message_thread_id: topicId,
		});
	});
}
