import type { Bot } from "grammy";
import type { BranchManager } from "../../branches/branch-manager.ts";
import type { TaskManager } from "../../tasks/task-manager.ts";
import { postCancelKeyboard } from "../keyboards.ts";

export function registerCancelCommand(
	bot: Bot,
	taskManager: TaskManager,
	branchManager: BranchManager,
): void {
	bot.command("cancel", async (ctx) => {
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

		if (["pushed", "cancelled"].includes(task.status)) {
			return ctx.reply("Task is already finished.");
		}

		// Pipeline handles stopping Claude via onTaskCancelled()
		await taskManager.cancel(task.id);

		// Check if there are remaining tasks in the branch
		const branch = branchManager.getBranchByTopicId(topicId);
		if (branch) {
			const remaining = branchManager.getTasksForBranch(branch.id);
			if (remaining.length > 0) {
				// Switch active to most recent remaining task
				const latest = remaining[
					remaining.length - 1
				] as (typeof remaining)[number];
				branchManager.setActiveTask(branch.id, latest.id);
				await ctx.reply(
					`Task "${task.taskName}" cancelled. Switched to task "${latest.taskName}".`,
					{ message_thread_id: topicId },
				);
				return;
			}
		}

		// No remaining tasks — offer to delete the topic
		await ctx.reply("Task cancelled. No tasks remaining. Delete this topic?", {
			reply_markup: postCancelKeyboard(task.id),
		});
	});
}
