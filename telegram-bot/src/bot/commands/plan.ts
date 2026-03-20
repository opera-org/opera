import type { Bot } from "grammy";
import type { BranchManager } from "../../branches/branch-manager.ts";
import type { TaskManager } from "../../tasks/task-manager.ts";

export function registerPlanCommand(
	bot: Bot,
	branchManager: BranchManager,
	taskManager: TaskManager,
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

		// /plan <message> → force plan mode for this message (re-plan with feedback)
		const text = ctx.message?.text ?? "";
		const argMatch = text.match(/^\/plan\s+(.+)$/s);

		if (argMatch) {
			const feedback = argMatch[1] as string;

			if (
				task.status === "planning" ||
				task.status === "approved" ||
				task.status === "executing"
			) {
				return ctx.reply(
					"Pipeline is working. Wait for it to finish before re-planning.",
					{ message_thread_id: topicId },
				);
			}

			await taskManager.replan(task.id, feedback);
			return;
		}

		// /plan (no args) → show current plan
		if (!task.planOutput) {
			return ctx.reply("No plan available yet.");
		}

		await ctx.reply(task.planOutput, { parse_mode: "Markdown" });
	});
}
