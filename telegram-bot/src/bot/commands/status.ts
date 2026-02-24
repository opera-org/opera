import type { Bot } from "grammy";
import type { BranchManager } from "../../branches/branch-manager.ts";
import type { TaskManager } from "../../tasks/task-manager.ts";

export function registerStatusCommand(
	bot: Bot,
	branchManager: BranchManager,
	taskManager: TaskManager,
): void {
	bot.command("status", async (ctx) => {
		// DM: show all active tasks
		if (ctx.chat?.type === "private") {
			const tasks = taskManager.getActiveTasks();
			if (tasks.length === 0) {
				return ctx.reply("No active tasks.");
			}
			const lines = tasks.map((t) => `• *${t.taskName}* — \`${t.status}\``);
			return ctx.reply(`*Active Tasks:*\n\n${lines.join("\n")}`, {
				parse_mode: "Markdown",
			});
		}

		// Group: show branches for this chat
		if (ctx.message?.message_thread_id) {
			return ctx.reply("Use /status in the General topic.");
		}

		const chatId = ctx.chat.id;
		const branches = branchManager.getBranchesByChatId(chatId);

		if (branches.length === 0) {
			return ctx.reply("No active branches.");
		}

		const lines = branches.map((b) => {
			const tasks = branchManager.getTasksForBranch(b.id);
			const taskCount = tasks.length;
			const activeTask = b.activeTaskId
				? tasks.find((t) => t.id === b.activeTaskId)
				: undefined;
			const activeInfo = activeTask
				? ` — active: \`${activeTask.taskName}\` (${activeTask.status})`
				: taskCount > 0
					? ` — ${taskCount} task(s)`
					: "";
			return `• *${b.branchName}*${activeInfo}`;
		});

		await ctx.reply(`*Active Branches:*\n\n${lines.join("\n")}`, {
			parse_mode: "Markdown",
		});
	});
}
