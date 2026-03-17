import type { Api, InlineKeyboard } from "grammy";
import { splitMessage } from "./formatting.ts";

/**
 * Manages a streaming message in a Telegram topic.
 * Handles edit-in-place for incremental updates and overflow to new messages
 * when the text exceeds Telegram's 4096 character limit.
 */
export class StreamingMessage {
	private messageIds: number[] = [];
	private lastText = "";
	private api: Api;
	private chatId: number;
	private topicId: number;

	constructor(api: Api, chatId: number, topicId: number) {
		this.api = api;
		this.chatId = chatId;
		this.topicId = topicId;
	}

	/**
	 * Update the streaming message with new accumulated text.
	 * Creates a new message on first call, edits on subsequent calls.
	 * Handles overflow to new messages at 4096 chars.
	 */
	async update(text: string): Promise<void> {
		if (text === this.lastText) return;
		this.lastText = text;

		const chunks = splitMessage(text);

		for (let i = 0; i < chunks.length; i++) {
			const chunk = chunks[i] as string;

			if (i < this.messageIds.length) {
				// Edit existing message (only if content changed)
				try {
					await this.api.editMessageText(
						this.chatId,
						this.messageIds[i] as number,
						chunk,
						{ parse_mode: "Markdown" },
					);
				} catch {
					// Edit may fail if content unchanged or message deleted — ignore
				}
			} else {
				// Send new message for overflow
				try {
					const msg = await this.api.sendMessage(this.chatId, chunk, {
						message_thread_id: this.topicId,
						parse_mode: "Markdown",
					});
					this.messageIds.push(msg.message_id);
				} catch (err) {
					console.error("[streaming] Failed to send message:", err);
				}
			}
		}
	}

	/**
	 * Finalize the streaming message with complete text and optional keyboard.
	 * Does a final edit to ensure the complete output is shown.
	 */
	async finalize(text: string, replyMarkup?: InlineKeyboard): Promise<void> {
		const chunks = splitMessage(text);

		for (let i = 0; i < chunks.length; i++) {
			const chunk = chunks[i] as string;
			const isLast = i === chunks.length - 1;

			if (i < this.messageIds.length) {
				const msgId = this.messageIds[i] as number;
				try {
					await this.api.editMessageText(this.chatId, msgId, chunk, {
						parse_mode: "Markdown",
						...(isLast && replyMarkup ? { reply_markup: replyMarkup } : {}),
					});
				} catch {
					// Text unchanged — if we just need to add keyboard, use editMessageReplyMarkup
					if (isLast && replyMarkup) {
						try {
							await this.api.editMessageReplyMarkup(this.chatId, msgId, {
								reply_markup: replyMarkup,
							});
						} catch {
							// Last resort: send a new message with the keyboard
							try {
								await this.api.sendMessage(this.chatId, "Plan ready:", {
									message_thread_id: this.topicId,
									reply_markup: replyMarkup,
								});
							} catch (err) {
								console.error("[streaming] Failed to add keyboard:", err);
							}
						}
					}
				}
			} else {
				try {
					const msg = await this.api.sendMessage(this.chatId, chunk, {
						message_thread_id: this.topicId,
						parse_mode: "Markdown",
						...(isLast && replyMarkup ? { reply_markup: replyMarkup } : {}),
					});
					this.messageIds.push(msg.message_id);
				} catch (err) {
					console.error("[streaming] Failed to send message:", err);
				}
			}
		}
	}

	/** Get all message IDs created by this streaming session. */
	getMessageIds(): number[] {
		return [...this.messageIds];
	}

	/** Whether any messages have been sent yet. */
	hasMessages(): boolean {
		return this.messageIds.length > 0;
	}
}

/**
 * Registry for active streaming sessions, keyed by taskId.
 */
export class StreamingRegistry {
	private sessions = new Map<string, StreamingMessage>();

	get(taskId: string): StreamingMessage | undefined {
		return this.sessions.get(taskId);
	}

	set(taskId: string, session: StreamingMessage): void {
		this.sessions.set(taskId, session);
	}

	delete(taskId: string): void {
		this.sessions.delete(taskId);
	}

	has(taskId: string): boolean {
		return this.sessions.has(taskId);
	}
}
