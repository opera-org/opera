import { approvalKeyboard, confirmStageKeyboard } from "../bot/keyboards.ts";
import type {
	PipelineHandler,
	SendToTopicFn,
	TaskState,
} from "../tasks/types.ts";

/**
 * Stub pipeline handler that returns mock responses.
 * Replace with real Claude Code + worktree + tmux integration.
 */
export class StubPipelineHandler implements PipelineHandler {
	private sendToTopic: SendToTopicFn | null = null;

	setSendToTopic(fn: SendToTopicFn): void {
		this.sendToTopic = fn;
	}

	private async send(
		task: TaskState,
		text: string,
		options?: Record<string, unknown>,
	): Promise<void> {
		if (!this.sendToTopic) {
			console.warn("[stub] sendToTopic not configured, message dropped");
			return;
		}
		await this.sendToTopic(task.chatId, task.topicId, text, options);
	}

	async onTaskCreated(task: TaskState): Promise<void> {
		await delay(1500);

		const mockPlan = [
			`**Plan for: ${task.taskName}**`,
			"",
			`> ${task.prompt}`,
			"",
			"**Proposed changes:**",
			"1. Analyze the codebase for relevant files",
			"2. Implement the requested changes",
			"3. Add tests for new functionality",
			"4. Update documentation if needed",
			"",
			"**Files to modify:**",
			"- `src/main.ts`",
			"- `src/utils.ts`",
			"- `tests/main.test.ts`",
			"",
			"*(This is a stub plan. Real pipeline will use Claude Code in plan mode.)*",
		].join("\n");

		task.planOutput = mockPlan;
		task.status = "plan_ready";

		await this.send(task, mockPlan, {
			parse_mode: "Markdown",
			reply_markup: approvalKeyboard(task.id),
		});
	}

	async onTaskApproved(task: TaskState): Promise<void> {
		await this.send(task, "Executing plan...");
		await delay(2000);

		const mockExecution = [
			`**Execution complete for: ${task.taskName}**`,
			"",
			"**Changes made:**",
			"- Modified `src/main.ts`: Added authentication check",
			"- Modified `src/utils.ts`: Added helper function",
			"- Created `tests/main.test.ts`: Added 3 test cases",
			"",
			"**Diff summary:** 3 files changed, +45 lines, -3 lines",
			"",
			"*(This is a stub execution. Real pipeline will use Claude Code executor.)*",
		].join("\n");

		task.executionOutput = mockExecution;
		task.status = "executed";

		await this.send(task, mockExecution, { parse_mode: "Markdown" });

		// Auto-prompt: show changed files then ask to stage
		await this.onFiles(task);
		await this.send(task, "Stage all changed files?", {
			reply_markup: confirmStageKeyboard(task.id),
		});
	}

	async onContinueExecution(task: TaskState, prompt: string): Promise<void> {
		await this.send(
			task,
			`Continuing with: "${prompt}"\n\nExecuting directly (interactive mode)...`,
		);
		await delay(2000);

		const mockOutput = [
			`**Continuation complete for: ${task.taskName}**`,
			"",
			`**Prompt:** ${prompt}`,
			"",
			"**Changes made:**",
			"- Applied requested changes directly",
			"",
			"*(This is a stub continuation. Real pipeline will resume Claude session.)*",
		].join("\n");

		task.executionOutput = mockOutput;
		task.status = "executed";

		await this.send(task, mockOutput, { parse_mode: "Markdown" });

		await this.onFiles(task);
		await this.send(task, "Stage all changed files?", {
			reply_markup: confirmStageKeyboard(task.id),
		});
	}

	async onTaskChangesRequested(
		task: TaskState,
		feedback: string,
	): Promise<void> {
		await this.send(task, `Received feedback: "${feedback}"\n\nRe-planning...`);
		await delay(1500);

		const revisedPlan = [
			`**Revised plan for: ${task.taskName}**`,
			"",
			`Based on feedback: "${feedback}"`,
			"",
			"**Updated proposed changes:**",
			"1. (Revised based on your feedback)",
			"2. Implement the requested changes",
			"3. Add tests",
			"",
			"*(This is a stub revised plan.)*",
		].join("\n");

		task.planOutput = revisedPlan;
		task.status = "plan_ready";

		await this.send(task, revisedPlan, {
			parse_mode: "Markdown",
			reply_markup: approvalKeyboard(task.id),
		});
	}

	async onTaskFinalized(
		task: TaskState,
		action: "commit" | "push",
	): Promise<void> {
		if (action === "commit") {
			await this.send(task, "*(Stub: git commit simulated.)*");
		} else {
			await this.send(task, "*(Stub: git push simulated. Task complete.)*");
		}
	}

	async onTaskCancelled(_task: TaskState): Promise<void> {
		// Stub: nothing to clean up
	}

	async onStage(task: TaskState): Promise<void> {
		const mockStage = [
			`**Staged changes for: ${task.taskName}**`,
			"",
			"```",
			"A  tests/main.test.ts",
			"M  src/main.ts",
			"M  src/utils.ts",
			"```",
			"",
			"*(Stub: git stage simulated.)*",
		].join("\n");

		await this.send(task, mockStage, { parse_mode: "Markdown" });
	}

	async onDiff(task: TaskState): Promise<void> {
		const mockDiff = [
			`**Diff for: ${task.taskName}**`,
			"",
			"```diff",
			"--- a/src/main.ts",
			"+++ b/src/main.ts",
			"@@ -1,5 +1,12 @@",
			" import { authenticate } from './utils';",
			" ",
			"+function checkAuth(user: User): boolean {",
			"+  return authenticate(user.token);",
			"+}",
			"+",
			" export function handleRequest(req: Request) {",
			"+  if (!checkAuth(req.user)) {",
			'+    throw new Error("Unauthorized");',
			"+  }",
			"   // handle request",
			" }",
			"```",
			"",
			"*(Stub: git diff simulated.)*",
		].join("\n");

		await this.send(task, mockDiff, { parse_mode: "Markdown" });
	}

	async onFiles(task: TaskState): Promise<void> {
		const mockFiles = [
			`**Changed files for: ${task.taskName}**`,
			"",
			"```",
			"M  src/main.ts         (+7, -0)",
			"M  src/utils.ts        (+12, -3)",
			"A  tests/main.test.ts  (+26, -0)",
			"```",
			"",
			"3 files changed, +45 insertions, -3 deletions",
			"",
			"*(Stub: file listing simulated.)*",
		].join("\n");

		await this.send(task, mockFiles, { parse_mode: "Markdown" });
	}
}

function delay(ms: number): Promise<void> {
	return new Promise((resolve) => setTimeout(resolve, ms));
}
