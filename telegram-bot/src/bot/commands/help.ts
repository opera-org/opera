import type { Bot } from "grammy";

const DM_HELP_TEXT = `*Opera TG Handler* — Commands:

*In DMs:*
/status — List all active projects
/help — Show this message

*In a project group (General topic):*
/task <name> <prompt> — Create a new task
/status — List active tasks in this project

*Inside a task topic:*
/plan — Show the current plan
/output — Show the last execution output
/gdiff — Show git diff of changes
/files — List changed files
/stage — Stage changes (with confirmation)
/commit — Commit changes (with confirmation)
/push — Push to remote (with confirmation)
/cancel — Cancel and discard task

_Projects are managed via the opera CLI._`;

const GROUP_HELP_TEXT = `*Opera TG Handler* — Commands:

*General topic:*
/task <name> <prompt> — Create a new task
/status — List active tasks in this project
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
	bot.command("help", (ctx) => {
		const text = ctx.chat?.type === "private" ? DM_HELP_TEXT : GROUP_HELP_TEXT;
		return ctx.reply(text, { parse_mode: "Markdown" });
	});

	bot.command("start", (ctx) => {
		if (ctx.chat?.type === "private") {
			return ctx.reply(
				"Welcome to Opera! Projects are managed via the opera CLI.\n\nSend /help for all commands.",
			);
		}
		return ctx.reply(
			"Opera is active in this group. Use /task <name> <prompt> in the General topic to create a task.\n\nSend /help for all commands.",
		);
	});
}
