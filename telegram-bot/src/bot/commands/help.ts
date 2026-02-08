import type { Bot } from "grammy";

const HELP_TEXT = `*Opera TG Handler* — Commands:

*General topic (admin):*
/task <name> <prompt> — Create a new task
/status — List all active tasks
/help — Show this message

*Inside a task topic:*
/plan — Show the current plan
/output — Show the last execution output
/gdiff — Show git diff of changes
/files — List changed files
/stage — Stage changes (with confirmation)
/commit — Commit changes (with confirmation)
/push — Push to remote (with confirmation)
/cancel — Cancel and discard task`;

export function registerHelpCommand(bot: Bot): void {
	bot.command("help", (ctx) =>
		ctx.reply(HELP_TEXT, { parse_mode: "Markdown" }),
	);

	bot.command("start", (ctx) =>
		ctx.reply(
			"Welcome to Opera! Use /task <name> <prompt> in the General topic to create a coding task.\n\nSend /help for all commands.",
		),
	);
}
