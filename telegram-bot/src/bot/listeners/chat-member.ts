import { type Bot, InlineKeyboard } from "grammy";
import type { ProjectManager } from "../../projects/project-manager.ts";

export function registerChatMemberListener(
	bot: Bot,
	projectManager: ProjectManager,
): void {
	bot.on("my_chat_member", async (ctx) => {
		const update = ctx.myChatMember;
		const newStatus = update.new_chat_member.status;
		const oldStatus = update.old_chat_member.status;

		// Only care about being newly added (not already a member/admin)
		const wasOut = ["left", "kicked"].includes(oldStatus);
		const isIn = ["member", "administrator"].includes(newStatus);
		if (!wasOut || !isIn) return;

		const chatId = update.chat.id;
		const chatType = update.chat.type;

		// Must be a group or supergroup
		if (chatType !== "supergroup" && chatType !== "group") return;

		// Already linked to a project?
		const existing = projectManager.getProjectByChatId(chatId);
		if (existing) {
			await ctx.api.sendMessage(
				chatId,
				`This group is already linked to project *${existing.projectName}*.`,
				{ parse_mode: "Markdown" },
			);
			return;
		}

		const pending = projectManager.getPendingProjects();

		if (pending.length === 0) {
			// No pending projects — this group was likely set up by the opera server
			// which will link it via the socket. Nothing to do here.
			return;
		}

		if (pending.length === 1) {
			const project = pending[0];
			if (!project) return;
			await linkProject(ctx.api, projectManager, project, chatId);
		} else {
			// Multiple pending — let user choose
			const keyboard = new InlineKeyboard();
			for (const p of pending) {
				keyboard.text(p.projectName, `link_project:${p.id}`).row();
			}
			await ctx.api.sendMessage(
				chatId,
				"Multiple projects are pending setup. Which project should use this group?",
				{ reply_markup: keyboard },
			);
		}
	});

	// ── Link project callback (when multiple pending) ──

	bot.callbackQuery(/^link_project:(.+)$/, async (ctx) => {
		const projectId = ctx.match[1] as string;
		const project = projectManager.getProject(projectId);

		if (!project || project.status !== "pending_group") {
			return ctx.answerCallbackQuery({
				text: "Project is no longer pending.",
			});
		}

		const chatId = ctx.callbackQuery.message?.chat.id;
		if (!chatId) {
			return ctx.answerCallbackQuery({ text: "Could not determine chat." });
		}

		await ctx.answerCallbackQuery({
			text: `Linking ${project.projectName}...`,
		});
		await ctx.editMessageReplyMarkup({
			reply_markup: { inline_keyboard: [] },
		});

		await linkProject(ctx.api, projectManager, project, chatId);
	});

	// ── Sync callbacks ──

	bot.callbackQuery(/^sync_yes:(.+)$/, async (ctx) => {
		const projectId = ctx.match[1] as string;
		await ctx.answerCallbackQuery({ text: "Syncing..." });
		await ctx.editMessageReplyMarkup({
			reply_markup: { inline_keyboard: [] },
		});
		await projectManager.syncProjectTopics(projectId, ctx.api, true);
	});

	bot.callbackQuery(/^sync_no:(.+)$/, async (ctx) => {
		const projectId = ctx.match[1] as string;
		await ctx.answerCallbackQuery({ text: "Starting fresh." });
		await ctx.editMessageReplyMarkup({
			reply_markup: { inline_keyboard: [] },
		});
		await projectManager.syncProjectTopics(projectId, ctx.api, false);
	});
}

async function linkProject(
	api: Api,
	projectManager: ProjectManager,
	project: { id: string; projectName: string },
	chatId: number,
): Promise<void> {
	// Check if forum mode is enabled
	const chatInfo = await api.getChat(chatId);
	if ("is_forum" in chatInfo && chatInfo.is_forum) {
		await projectManager.linkGroup(project.id, chatId);
		await api.sendMessage(
			chatId,
			`Project *${project.projectName}* is now active!`,
			{ parse_mode: "Markdown" },
		);
		await projectManager.promptSync(project.id, api);
	} else {
		await projectManager.linkGroup(project.id, chatId);
		await api.sendMessage(
			chatId,
			[
				`Project *${project.projectName}* is linked to this group.`,
				"",
				"Please enable *Topics* in the group settings to finish setup.",
				"Once enabled, use /task to create tasks.",
			].join("\n"),
			{ parse_mode: "Markdown" },
		);
	}
}

type Api = import("grammy").Api;
