const MAX_MESSAGE_LENGTH = 4096;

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
