import type { Bot } from "grammy";
import type { TaskManager } from "../../tasks/task-manager.ts";

export function registerStatusCommand(
	bot: Bot,
	taskManager: TaskManager,
): void {
	bot.command("status", async (ctx) => {
		if (ctx.message?.message_thread_id) {
			return ctx.reply("Use /status in the General topic.");
		}

		const tasks = taskManager.getActiveTasks();

		if (tasks.length === 0) {
			return ctx.reply("No active tasks.");
		}

		const lines = tasks.map((t) => `• *${t.taskName}* — \`${t.status}\``);

		await ctx.reply(`*Active Tasks:*\n\n${lines.join("\n")}`, {
			parse_mode: "Markdown",
		});
	});
}
