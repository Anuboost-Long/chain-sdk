/**
 * Structural contract for the AgentServer capability.
 * See CONTRACT.md for the semantic contract this type shape must satisfy.
 */

export interface AgentServerRequest {
	method: string;
	path: string;
	headers: Record<string, string>;
	body: string;
}

export interface AgentServerResponse {
	status: number;
	headers?: Record<string, string>;
	body: string;
}

/** Hold the request open; native answers it, the app or the clock ends the wait. */
export interface AgentServerDefer {
	/** The app's own name for this held request; unique among held requests. */
	key: string;
	/** Native sends `onTimeout` itself after this long, whatever the webview is doing. */
	timeoutMs: number;
	onTimeout: AgentServerResponse;
}

/** Answer with headers now, then keep the connection open for `write()`. */
export interface AgentServerStream {
	/** The app's own name for this stream; unique among held requests. */
	id: string;
	/** Default 200. */
	status?: number;
	headers?: Record<string, string>;
	/** Native writes `chunk` every `everyMs` so a closed client is noticed while the app is quiet. */
	keepAlive?: { everyMs: number; chunk: string };
}

export type AgentServerHandlerResult =
	AgentServerResponse | { defer: AgentServerDefer } | { stream: AgentServerStream };

export type AgentServerHandler = (request: AgentServerRequest) => Promise<AgentServerHandlerResult>;

/**
 * `client`: the caller hung up. `app`: `end()`. `stopped`: `stop()`.
 * `reload`: the page that owned the handler reloaded.
 */
export type AgentServerStreamCloseReason = 'client' | 'app' | 'stopped' | 'reload';

export interface AgentServerInfo {
	port: number;
}

export interface AgentServerApi {
	start(handler: AgentServerHandler, options?: { port?: number }): Promise<AgentServerInfo>;
	stop(): Promise<void>;
	/** Answers a deferred request. `false` when the key is unknown or already answered. */
	complete(key: string, response: AgentServerResponse): Promise<boolean>;
	/** Queues `chunk` on an open stream. `false` when the stream is unknown or closed. */
	write(streamId: string, chunk: string): Promise<boolean>;
	/** Closes an open stream. `false` when the stream is unknown or already closed. */
	end(streamId: string): Promise<boolean>;
	onStreamClosed(
		listener: (event: { id: string; reason: AgentServerStreamCloseReason }) => void
	): () => void;
}
