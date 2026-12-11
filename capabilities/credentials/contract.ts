/**
 * Structural contract for the Credentials capability.
 * See CONTRACT.md for the semantic contract this type shape must satisfy.
 */

export interface CredentialsApi {
	/** `true` if a real OS credential store is usable now. Never rejects; only reads. */
	available(): Promise<boolean>;
	/**
	 * Creates or replaces the secret for `key`. Rejects `UNSUPPORTED` when there is
	 * no OS store — nothing is stored anywhere else (see CONTRACT.md).
	 */
	set(key: string, secret: string): Promise<void>;
	/** The secret, or `null` if `key` has none. */
	get(key: string): Promise<string | null>;
	/** Deletes the entry without reading it. Idempotent. */
	remove(key: string): Promise<void>;
}
