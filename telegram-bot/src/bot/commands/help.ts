import type { Bot } from "grammy";
import type { ProjectManager } from "../../projects/project-manager.ts";
import { linkProject } from "../listeners/chat-member.ts";

const DM_HELP_TEXT = `*Opera TG Handler* — Commands:

*In DMs:*
/status — List all active projects
/help — Show this message

*In a project group (General topic):*
/branch <name> <prompt> — Create a new branch (forum topic)
/status — List active branches in this project

*Inside a branch topic:*
/task <name> <prompt> — Create a new task (Claude session)
/tasks — List all tasks in this branch
/switch <N> — Switch active task
/plan — Show the current plan
/plan <msg> — Re-enter plan mode with a message
/output — Show the last execution output
/gdiff — Show git diff of changes
/files — List changed files
/stage — Stage changes (with confirmation)
/commit — Commit changes (with confirmation)
/push — Push to remote (with confirmation)
/cancel — Cancel the active task

_After execution, messages go directly to Claude (no approval needed). Use /plan <msg> to re-enter plan mode._

_Projects are managed via the opera CLI._`;

const GROUP_HELP_TEXT = `*Opera TG Handler* — Commands:

*General topic:*
/branch <name> <prompt> — Create a new branch (forum topic)
/status — List active branches in this project
/help — Show this message

*Inside a branch topic:*
/task <name> <prompt> — Create a new task (Claude session)
/tasks — List all tasks in this branch
/switch <N> — Switch active task
/plan — Show the current plan
/plan <msg> — Re-enter plan mode with a message
/output — Show the last execution output
/gdiff — Show git diff of changes
/files — List changed files
/stage — Stage changes (with confirmation)
/commit — Commit changes (with confirmation)
/push — Push to remote (with confirmation)
/cancel — Cancel the active task

_After execution, messages go directly to Claude (no approval needed). Use /plan <msg> to re-enter plan mode._`;

export function registerHelpCommand(
	bot: Bot,
	projectManager: ProjectManager,
): void {
	bot.command("help", (ctx) => {
		const text = ctx.chat?.type === "private" ? DM_HELP_TEXT : GROUP_HELP_TEXT;
		return ctx.reply(text, { parse_mode: "Markdown" });
	});

	bot.command("start", async (ctx) => {
		if (ctx.chat?.type === "private") {
			return ctx.reply(
				"Welcome to Opera! Projects are managed via the opera CLI.\n\nSend /help for all commands.",
			);
		}

		// Group context: check for deep link payload (project name)
		const payload = ctx.match;
		if (payload) {
			const project = projectManager.getProjectByName(payload);
			if (project && project.status === "pending_group") {
				const chatId = ctx.chat.id;

				// Check if this group is already linked to another project
				const existingForChat = projectManager.getProjectByChatId(chatId);
				if (existingForChat) {
					return ctx.reply(
						`This group is already linked to project *${existingForChat.projectName}*.`,
						{ parse_mode: "Markdown" },
					);
				}

				await linkProject(ctx.api, projectManager, project, chatId);
				return;
			}
		}

		return ctx.reply(
			"Opera is active in this group. Use /branch <name> <prompt> in the General topic to create a branch.\n\nSend /help for all commands.",
		);
	});
}
