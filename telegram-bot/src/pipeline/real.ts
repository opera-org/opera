import { splitMessage } from "../bot/formatting.ts";
import type { BranchManager } from "../branches/branch-manager.ts";
import type { ProjectManager } from "../projects/project-manager.ts";
import type { OperaClient } from "../socket/opera-client.ts";
import type { TaskManager } from "../tasks/task-manager.ts";
import type {
	PipelineHandler,
	SendToTopicFn,
	TaskState,
} from "../tasks/types.ts";

/**
 * Real pipeline handler that communicates with the Opera server
 * to spawn Claude Code in headless mode and run git operations.
 *
 * All methods are fire-and-forget: they send commands to the server
 * and return immediately. Completion notifications arrive asynchronously
 * via the socket server's task:completed handler.
 */
export class RealPipelineHandler implements PipelineHandler {
	private sendToTopic: SendToTopicFn | null = null;

	constructor(
		private operaClient: OperaClient,
		_taskManager: TaskManager,
		private branchManager: BranchManager,
		private projectManager: ProjectManager,
	) {}

	setSendToTopic(fn: SendToTopicFn): void {
		this.sendToTopic = fn;
	}

	private async send(
		task: TaskState,
		text: string,
		options?: Record<string, unknown>,
	): Promise<void> {
		if (!this.sendToTopic) {
			console.warn("[pipeline] sendToTopic not configured, message dropped");
			return;
		}
		await this.sendToTopic(task.chatId, task.topicId, text, options);
	}

	/** Resolve project name from task. */
	private getProjectName(task: TaskState): string | undefined {
		if (!task.projectId) return undefined;
		const project = this.projectManager.getProject(task.projectId);
		return project?.projectName;
	}

	/** Resolve the branch name from the task's branchId. */
	private getBranchName(task: TaskState): string | undefined {
		if (!task.branchId) return undefined;
		const branch = this.branchManager.getBranch(task.branchId);
		return branch?.branchName;
	}

	async onTaskCreated(task: TaskState): Promise<void> {
		const projectName = this.getProjectName(task);
		const branchName = this.getBranchName(task);

		if (!projectName || !branchName) {
			await this.send(
				task,
				"Cannot start planning: project or branch not linked.",
			);
			return;
		}

		const result = await this.operaClient.claudeSpawnPlan({
			project: projectName,
			branch: branchName,
			task: task.taskName,
			prompt: task.prompt,
			sessionId: task.plannerSessionId,
		});

		if (!result.ok) {
			console.warn(`[pipeline] claudeSpawnPlan failed: ${result.error}`);
			await this.send(task, `Failed to start planning: ${result.error}`);
		}
		// Don't update task state here — completion handler will do it
	}

	async onTaskApproved(task: TaskState): Promise<void> {
		const projectName = this.getProjectName(task);
		const branchName = this.getBranchName(task);

		if (!projectName || !branchName) {
			await this.send(task, "Cannot execute: project or branch not linked.");
			return;
		}

		if (!task.plannerSessionId) {
			await this.send(
				task,
				"Cannot execute: no planner session ID. Try re-planning.",
			);
			return;
		}

		const result = await this.operaClient.claudeSpawnExecute({
			project: projectName,
			branch: branchName,
			task: task.taskName,
			sessionId: task.plannerSessionId,
		});

		if (!result.ok) {
			console.warn(`[pipeline] claudeSpawnExecute failed: ${result.error}`);
			await this.send(task, `Failed to start execution: ${result.error}`);
		}
	}

	async onContinueExecution(task: TaskState, prompt: string): Promise<void> {
		const projectName = this.getProjectName(task);
		const branchName = this.getBranchName(task);

		if (!projectName || !branchName) {
			await this.send(task, "Cannot continue: project or branch not linked.");
			return;
		}

		// Use the latest session: executorSessionId (from last execution) or plannerSessionId
		const sessionId = task.executorSessionId ?? task.plannerSessionId;
		if (!sessionId) {
			await this.send(
				task,
				"Cannot continue: no session ID. Try creating a new task.",
			);
			return;
		}

		const result = await this.operaClient.claudeSpawnExecute({
			project: projectName,
			branch: branchName,
			task: task.taskName,
			sessionId,
			prompt,
		});

		if (!result.ok) {
			console.warn(
				`[pipeline] claudeSpawnExecute (continue) failed: ${result.error}`,
			);
			await this.send(task, `Failed to continue execution: ${result.error}`);
		}
	}

	async onTaskChangesRequested(
		task: TaskState,
		feedback: string,
	): Promise<void> {
		const projectName = this.getProjectName(task);
		const branchName = this.getBranchName(task);

		if (!projectName || !branchName) {
			await this.send(task, "Cannot re-plan: project or branch not linked.");
			return;
		}

		await this.send(task, "Re-planning with your feedback...");

		// If execution was already attempted, the session context is tainted
		// (contains execution attempts, permission errors, etc).
		// Start a fresh planning session with the original prompt + feedback combined.
		const shouldResume = !task.executorSessionId;
		const prompt = shouldResume
			? feedback
			: `Original task: ${task.prompt}\n\nFeedback: ${feedback}`;

		const result = await this.operaClient.claudeSpawnPlan({
			project: projectName,
			branch: branchName,
			task: task.taskName,
			prompt,
			sessionId: shouldResume ? task.plannerSessionId : undefined,
		});

		if (!result.ok) {
			console.warn(
				`[pipeline] claudeSpawnPlan (replan) failed: ${result.error}`,
			);
			await this.send(task, `Failed to re-plan: ${result.error}`);
		}
	}

	async onTaskFinalized(
		task: TaskState,
		action: "commit" | "push",
	): Promise<void> {
		const projectName = this.getProjectName(task);
		const branchName = this.getBranchName(task);

		if (!projectName || !branchName) {
			await this.send(task, `Cannot ${action}: project or branch not linked.`);
			return;
		}

		if (action === "commit") {
			const { generateCommitMessage } = await import("../bot/formatting.ts");
			const message = generateCommitMessage(task.prompt);
			const result = await this.operaClient.gitCommit({
				project: projectName,
				branch: branchName,
				message,
			});

			if (result.ok) {
				const output =
					(result.data as { output?: string })?.output ?? "Committed.";
				await this.send(task, output);
			} else {
				await this.send(task, `Commit failed: ${result.error}`);
			}
		} else {
			const result = await this.operaClient.gitPush({
				project: projectName,
				branch: branchName,
			});

			if (result.ok) {
				const output =
					(result.data as { output?: string })?.output ?? "Pushed.";
				await this.send(task, output);
			} else {
				await this.send(task, `Push failed: ${result.error}`);
			}
		}
	}

	async onTaskCancelled(task: TaskState): Promise<void> {
		const projectName = this.getProjectName(task);
		const branchName = this.getBranchName(task);

		if (projectName && branchName) {
			const result = await this.operaClient.claudeStop({
				project: projectName,
				branch: branchName,
				task: task.taskName,
			});
			if (!result.ok) {
				console.warn(`[pipeline] claudeStop failed: ${result.error}`);
			}
		}
	}

	async onStage(task: TaskState): Promise<void> {
		const projectName = this.getProjectName(task);
		const branchName = this.getBranchName(task);

		if (!projectName || !branchName) {
			await this.send(task, "Cannot stage: project or branch not linked.");
			return;
		}

		const result = await this.operaClient.gitStage({
			project: projectName,
			branch: branchName,
		});

		if (result.ok) {
			const output =
				(result.data as { output?: string })?.output ?? "Changes staged.";
			await this.send(task, output, { parse_mode: "Markdown" });
		} else {
			await this.send(task, `Stage failed: ${result.error}`);
		}
	}

	async onDiff(task: TaskState): Promise<void> {
		const projectName = this.getProjectName(task);
		const branchName = this.getBranchName(task);

		if (!projectName || !branchName) {
			await this.send(task, "Cannot get diff: project or branch not linked.");
			return;
		}

		const result = await this.operaClient.gitDiff({
			project: projectName,
			branch: branchName,
		});

		if (result.ok) {
			const output =
				(result.data as { output?: string })?.output ?? "No changes.";
			const formatted = `\`\`\`diff\n${output}\n\`\`\``;
			const chunks = splitMessage(formatted);
			for (const chunk of chunks) {
				await this.send(task, chunk, { parse_mode: "Markdown" });
			}
		} else {
			await this.send(task, `Diff failed: ${result.error}`);
		}
	}

	async onFiles(task: TaskState): Promise<void> {
		const projectName = this.getProjectName(task);
		const branchName = this.getBranchName(task);

		if (!projectName || !branchName) {
			await this.send(task, "Cannot list files: project or branch not linked.");
			return;
		}

		const result = await this.operaClient.gitFiles({
			project: projectName,
			branch: branchName,
		});

		if (result.ok) {
			const output =
				(result.data as { output?: string })?.output ?? "No changed files.";
			await this.send(task, `\`\`\`\n${output}\n\`\`\``, {
				parse_mode: "Markdown",
			});
		} else {
			await this.send(task, `Files failed: ${result.error}`);
		}
	}
}
