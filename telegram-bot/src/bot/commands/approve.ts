import type { Bot } from "grammy";
import type { BranchManager } from "../../branches/branch-manager.ts";
import type { ProjectManager } from "../../projects/project-manager.ts";
import type { OperaClient } from "../../socket/opera-client.ts";
import type { TaskManager } from "../../tasks/task-manager.ts";
import type { TaskState } from "../../tasks/types.ts";
import {
	confirmCommitKeyboard,
	confirmPushKeyboard,
	postCancelKeyboard,
	postPushKeyboard,
} from "../keyboards.ts";

/** Resolve project name from a task, returns undefined if not found. */
function getProjectName(
	task: TaskState,
	projectManager: ProjectManager,
): string | undefined {
	if (!task.projectId) return undefined;
	const project = projectManager.getProject(task.projectId);
	return project?.projectName;
}

/** Resolve branch name from a task, returns undefined if not found. */
function getBranchName(
	task: TaskState,
	branchManager: BranchManager,
): string | undefined {
	if (!task.branchId) return undefined;
	const branch = branchManager.getBranch(task.branchId);
	return branch?.branchName;
}

export function registerApproveCallbacks(
	bot: Bot,
	taskManager: TaskManager,
	branchManager: BranchManager,
	projectManager: ProjectManager,
	operaClient: OperaClient,
): void {
	// --- Plan approval flow ---

	bot.callbackQuery(/^approve:(.+)$/, async (ctx) => {
		const taskId = ctx.match[1] as string;
		const task = taskManager.getTask(taskId);

		if (!task || task.status !== "plan_ready") {
			return ctx.answerCallbackQuery({
				text: "Task is not awaiting approval.",
			});
		}

		await ctx.answerCallbackQuery({ text: "Approved! Starting execution..." });
		await ctx.editMessageReplyMarkup({ reply_markup: { inline_keyboard: [] } });
		await taskManager.approve(taskId);

		// Spawn Claude on the opera server (non-blocking)
		const projectName = getProjectName(task, projectManager);
		const branchName = getBranchName(task, branchManager);
		if (projectName && branchName) {
			const result = await operaClient.claudeSpawn({
				project: projectName,
				branch: branchName,
				task: task.taskName,
			});
			if (!result.ok) {
				console.warn(
					`[opera] claudeSpawn failed for ${projectName}/${task.taskName}: ${result.error}`,
				);
				await ctx.api
					.sendMessage(
						task.chatId,
						`⚠ Could not spawn Claude: ${result.error}`,
						{ message_thread_id: task.topicId },
					)
					.catch(() => {});
			}
		}
	});

	bot.callbackQuery(/^changes:(.+)$/, async (ctx) => {
		const taskId = ctx.match[1] as string;
		const task = taskManager.getTask(taskId);

		if (!task || task.status !== "plan_ready") {
			return ctx.answerCallbackQuery({
				text: "Task is not awaiting approval.",
			});
		}

		await ctx.answerCallbackQuery({
			text: "Send your feedback in this topic.",
		});
		await ctx.editMessageReplyMarkup({ reply_markup: { inline_keyboard: [] } });
		await taskManager.requestChanges(taskId);

		await ctx.api.sendMessage(
			task.chatId,
			"Send your change requests as a message in this topic.",
			{ message_thread_id: task.topicId },
		);
	});

	bot.callbackQuery(/^cancel:(.+)$/, async (ctx) => {
		const taskId = ctx.match[1] as string;
		const task = taskManager.getTask(taskId);

		if (!task) {
			return ctx.answerCallbackQuery({ text: "Task not found." });
		}

		await ctx.answerCallbackQuery({ text: "Task cancelled." });
		await ctx.editMessageReplyMarkup({ reply_markup: { inline_keyboard: [] } });
		await taskManager.cancel(taskId);

		// Stop Claude on the opera server (non-blocking)
		const projectName = getProjectName(task, projectManager);
		const branchName = getBranchName(task, branchManager);
		if (projectName && branchName) {
			const result = await operaClient.claudeStop({
				project: projectName,
				branch: branchName,
				task: task.taskName,
			});
			if (!result.ok) {
				console.warn(
					`[opera] claudeStop failed for ${projectName}/${task.taskName}: ${result.error}`,
				);
			}
		}

		await ctx.api.sendMessage(
			task.chatId,
			"Task cancelled. Delete this topic?",
			{
				message_thread_id: task.topicId,
				reply_markup: postCancelKeyboard(taskId),
			},
		);
	});

	bot.callbackQuery(/^cancel_keep:(.+)$/, async (ctx) => {
		await ctx.answerCallbackQuery({ text: "Topic kept." });
		await ctx.editMessageReplyMarkup({ reply_markup: { inline_keyboard: [] } });
	});

	bot.callbackQuery(/^cancel_delete:(.+)$/, async (ctx) => {
		const taskId = ctx.match[1] as string;
		const task = taskManager.getTask(taskId);

		if (!task) {
			return ctx.answerCallbackQuery({ text: "Task not found." });
		}

		await ctx.answerCallbackQuery({ text: "Deleting topic..." });
		await ctx.editMessageReplyMarkup({ reply_markup: { inline_keyboard: [] } });

		// Stop Claude + remove branch on the opera server (non-blocking)
		const projectName = getProjectName(task, projectManager);
		const branchName = getBranchName(task, branchManager);
		if (projectName && branchName) {
			await operaClient
				.claudeStop({
					project: projectName,
					branch: branchName,
					task: task.taskName,
				})
				.catch(() => {});
			const result = await operaClient.branchRemove({
				project: projectName,
				branch: branchName,
			});
			if (!result.ok) {
				console.warn(
					`[opera] branchRemove failed for ${projectName}/${task.taskName}: ${result.error}`,
				);
			}
		}

		// Remove branch state if it exists
		if (task.branchId) {
			await branchManager.removeBranch(task.branchId);
		}

		try {
			await ctx.api.deleteForumTopic(task.chatId, task.topicId);
		} catch {
			try {
				await ctx.api.closeForumTopic(task.chatId, task.topicId);
			} catch {
				// Already gone
			}
		}
	});

	// --- Stage confirmation ---

	bot.callbackQuery(/^stage_yes:(.+)$/, async (ctx) => {
		const taskId = ctx.match[1] as string;
		const task = taskManager.getTask(taskId);

		if (!task) {
			return ctx.answerCallbackQuery({ text: "Task not found." });
		}

		await ctx.answerCallbackQuery({ text: "Staging changes..." });
		await ctx.editMessageReplyMarkup({ reply_markup: { inline_keyboard: [] } });
		await taskManager.stage(taskId);

		// Auto-prompt commit
		const branch = task.branchName ?? `task/${task.taskName}`;
		const { generateCommitMessage } = await import("../formatting.ts");
		const commitMsg = generateCommitMessage(task.prompt);

		const summary = [
			"*Commit summary:*",
			"",
			`*Branch:* \`${branch}\``,
			`*Message:* \`${commitMsg}\``,
			"",
			"Proceed with commit?",
		].join("\n");

		await ctx.api.sendMessage(task.chatId, summary, {
			message_thread_id: task.topicId,
			parse_mode: "Markdown",
			reply_markup: confirmCommitKeyboard(taskId),
		});
	});

	bot.callbackQuery(/^stage_no:(.+)$/, async (ctx) => {
		await ctx.answerCallbackQuery({
			text: "OK. Use /stage, /commit, /push when ready.",
		});
		await ctx.editMessageReplyMarkup({ reply_markup: { inline_keyboard: [] } });
	});

	// --- Commit confirmation ---

	bot.callbackQuery(/^commit_yes:(.+)$/, async (ctx) => {
		const taskId = ctx.match[1] as string;
		const task = taskManager.getTask(taskId);

		if (!task) {
			return ctx.answerCallbackQuery({ text: "Task not found." });
		}

		if (task.status !== "executed") {
			return ctx.answerCallbackQuery({ text: "Task is not ready to commit." });
		}

		await ctx.answerCallbackQuery({ text: "Committing..." });
		await ctx.editMessageReplyMarkup({ reply_markup: { inline_keyboard: [] } });
		await taskManager.commit(taskId);

		// Auto-prompt push
		const branch = task.branchName ?? `task/${task.taskName}`;
		const remote = "origin";

		const summary = [
			"*Push summary:*",
			"",
			`*Branch:* \`${branch}\``,
			`*Remote:* \`${remote}\``,
			"",
			`Push \`${branch}\` to \`${remote}\`?`,
		].join("\n");

		await ctx.api.sendMessage(task.chatId, summary, {
			message_thread_id: task.topicId,
			parse_mode: "Markdown",
			reply_markup: confirmPushKeyboard(taskId),
		});
	});

	bot.callbackQuery(/^commit_no:(.+)$/, async (ctx) => {
		await ctx.answerCallbackQuery({
			text: "OK. Use /commit, /push when ready.",
		});
		await ctx.editMessageReplyMarkup({ reply_markup: { inline_keyboard: [] } });
	});

	// --- Push confirmation ---

	bot.callbackQuery(/^push_yes:(.+)$/, async (ctx) => {
		const taskId = ctx.match[1] as string;
		const task = taskManager.getTask(taskId);

		if (!task) {
			return ctx.answerCallbackQuery({ text: "Task not found." });
		}

		if (!["executed", "committed"].includes(task.status)) {
			return ctx.answerCallbackQuery({ text: "Task is not ready to push." });
		}

		await ctx.answerCallbackQuery({ text: "Pushing..." });
		await ctx.editMessageReplyMarkup({ reply_markup: { inline_keyboard: [] } });
		await taskManager.push(taskId);

		await ctx.api.sendMessage(
			task.chatId,
			"Pushed successfully. What would you like to do with this topic?",
			{
				message_thread_id: task.topicId,
				reply_markup: postPushKeyboard(taskId),
			},
		);
	});

	bot.callbackQuery(/^push_no:(.+)$/, async (ctx) => {
		await ctx.answerCallbackQuery({ text: "OK. Use /push when ready." });
		await ctx.editMessageReplyMarkup({ reply_markup: { inline_keyboard: [] } });
	});

	// --- Post-push topic cleanup ---

	bot.callbackQuery(/^close:(.+)$/, async (ctx) => {
		const taskId = ctx.match[1] as string;
		const task = taskManager.getTask(taskId);

		if (!task) {
			return ctx.answerCallbackQuery({ text: "Task not found." });
		}

		await ctx.answerCallbackQuery({ text: "Closing topic..." });
		await ctx.editMessageReplyMarkup({ reply_markup: { inline_keyboard: [] } });

		// Ensure task is marked terminal
		if (!["pushed", "cancelled", "failed"].includes(task.status)) {
			task.status = "pushed";
			taskManager.updateTask(task);
		}

		try {
			await ctx.api.closeForumTopic(task.chatId, task.topicId);
		} catch {
			// Already closed
		}
	});

	bot.callbackQuery(/^closedelete:(.+)$/, async (ctx) => {
		const taskId = ctx.match[1] as string;
		const task = taskManager.getTask(taskId);

		if (!task) {
			return ctx.answerCallbackQuery({ text: "Task not found." });
		}

		await ctx.answerCallbackQuery({ text: "Deleting topic..." });
		await ctx.editMessageReplyMarkup({ reply_markup: { inline_keyboard: [] } });

		// Ensure task is marked terminal
		if (!["pushed", "cancelled", "failed"].includes(task.status)) {
			task.status = "pushed";
			taskManager.updateTask(task);
		}

		// Remove branch state if it exists
		if (task.branchId) {
			await branchManager.removeBranch(task.branchId);
		}

		try {
			await ctx.api.deleteForumTopic(task.chatId, task.topicId);
		} catch {
			try {
				await ctx.api.closeForumTopic(task.chatId, task.topicId);
			} catch {
				// Already closed
			}
		}
	});
}
