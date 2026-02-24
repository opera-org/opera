import type { Bot } from "grammy";
import type { ProjectManager } from "../../projects/project-manager.ts";
import type { OperaClient } from "../../socket/opera-client.ts";
import type { TaskManager } from "../../tasks/task-manager.ts";
import { postCancelKeyboard } from "../keyboards.ts";

export function registerCancelCommand(
	bot: Bot,
	taskManager: TaskManager,
	projectManager: ProjectManager,
	operaClient: OperaClient,
): void {
	bot.command("cancel", async (ctx) => {
		const topicId = ctx.message?.message_thread_id;
		if (!topicId) {
			return ctx.reply("This command must be used inside a task topic.");
		}

		const task = taskManager.getTaskByTopicId(topicId);
		if (!task) {
			return ctx.reply("No task found for this topic.");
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

		await ctx.reply("Task cancelled. Delete this topic?", {
			reply_markup: postCancelKeyboard(task.id),
		});
	});
}
