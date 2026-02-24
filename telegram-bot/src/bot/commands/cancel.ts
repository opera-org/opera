import type { Bot } from "grammy";
import type { BranchManager } from "../../branches/branch-manager.ts";
import type { ProjectManager } from "../../projects/project-manager.ts";
import type { OperaClient } from "../../socket/opera-client.ts";
import type { TaskManager } from "../../tasks/task-manager.ts";
import { postCancelKeyboard } from "../keyboards.ts";

export function registerCancelCommand(
	bot: Bot,
	taskManager: TaskManager,
	branchManager: BranchManager,
	projectManager: ProjectManager,
	operaClient: OperaClient,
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

		await taskManager.cancel(task.id);

		// Stop Claude on the opera server (non-blocking)
		if (task.projectId) {
			const project = projectManager.getProject(task.projectId);
			if (project) {
				const result = await operaClient.claudeStop({
					project: project.projectName,
					branch: task.taskName,
					task: task.taskName,
				});
				if (!result.ok) {
					console.warn(
						`[opera] claudeStop failed for ${project.projectName}/${task.taskName}: ${result.error}`,
					);
				}
			}
		}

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
