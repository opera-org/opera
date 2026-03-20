const MAX_MESSAGE_LENGTH = 4096;

/**
 * Generate a conventional commit message from a task prompt.
 * Auto-detects prefix (feat/fix/refactor/chore/docs) from keywords.
 * Returns a single clean line, max 72 chars.
 */
export function generateCommitMessage(prompt: string): string {
	const lower = prompt.toLowerCase();

	let prefix = "feat";
	if (/\b(fix|bug|patch|broken|issue|error)\b/.test(lower)) {
		prefix = "fix";
	} else if (
		/\b(refactor|restructure|reorganize|clean\s*up|simplify)\b/.test(lower)
	) {
		prefix = "refactor";
	} else if (/\b(doc|readme|comment|documentation)\b/.test(lower)) {
		prefix = "docs";
	} else if (/\b(test|spec|coverage)\b/.test(lower)) {
		prefix = "test";
	} else if (/\b(chore|config|setup|ci|lint|format)\b/.test(lower)) {
		prefix = "chore";
	} else if (/\b(style|css|ui|layout|design)\b/.test(lower)) {
		prefix = "style";
	}

	// Clean up the prompt into a commit summary
	let summary = prompt
		.replace(/^(please|can you|could you|i want to|i need to)\s+/i, "")
		.replace(/\s+/g, " ")
		.trim();

	// Lowercase first char
	if (summary.length > 0) {
		summary = summary[0]!.toLowerCase() + summary.slice(1);
	}

	// Remove trailing period
	summary = summary.replace(/\.$/, "");

	// Truncate to fit within 72 chars with prefix
	const maxSummaryLen = 72 - prefix.length - 2; // "prefix: " = prefix + ": "
	if (summary.length > maxSummaryLen) {
		summary = `${summary.slice(0, maxSummaryLen - 3)}...`;
	}

	return `${prefix}: ${summary}`;
}

/**
 * Split a long text into chunks that fit Telegram's message limit.
 * Tries to split at newlines to preserve formatting.
 */
export function splitMessage(text: string): string[] {
	if (text.length <= MAX_MESSAGE_LENGTH) return [text];

	const chunks: string[] = [];
	let remaining = text;

	while (remaining.length > 0) {
		if (remaining.length <= MAX_MESSAGE_LENGTH) {
			chunks.push(remaining);
			break;
		}

		// Try to find a good split point (newline) near the limit
		let splitAt = remaining.lastIndexOf("\n", MAX_MESSAGE_LENGTH);
		if (splitAt === -1 || splitAt < MAX_MESSAGE_LENGTH * 0.5) {
			// No good newline found, split at limit
			splitAt = MAX_MESSAGE_LENGTH;
		}

		chunks.push(remaining.slice(0, splitAt));
		remaining = remaining.slice(splitAt).trimStart();
	}

	return chunks;
}
