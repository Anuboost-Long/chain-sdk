import {
	capabilityNames,
	readCapability,
	readContractSource,
	type CapabilityMeta,
	type SupportLevel
} from '@/lib/capabilities';
import { chainDark, chainLight } from '@/lib/code-themes';
import clsx from 'clsx';
import Link from 'next/link';
import { codeToHtml } from 'shiki';

const supportLabel: Record<SupportLevel, string> = {
	tested: 'Tested',
	experimental: 'Experimental',
	partial: 'Partial',
	'not-started': 'Not yet',
	unverified: 'Written, not run',
	'not-planned': 'Not planned'
};

const platformLabel = { macos: 'macOS', windows: 'Windows', linux: 'Linux' } as const;

const statusLabel: Record<CapabilityMeta['status'], string> = {
	draft: 'Draft',
	experimental: 'Experimental',
	stable: 'Stable'
};

function SupportValue({ level }: Readonly<{ level: SupportLevel }>) {
	const available = level === 'tested' || level === 'experimental' || level === 'partial';
	return (
		<span className="inline-flex items-center gap-2">
			<span
				aria-hidden="true"
				className={clsx('size-2 rounded-full', available ? 'bg-lime' : 'border border-ink-faint')}
			/>
			<span className={available ? 'text-ink' : 'text-ink-muted'}>{supportLabel[level]}</span>
		</span>
	);
}

/** Where a capability runs, read from its component.json at build time. */
export function PlatformSupport({ name }: Readonly<{ name: string }>) {
	const meta = readCapability(name);
	return (
		<dl className="not-prose my-6 grid grid-cols-2 gap-x-8 gap-y-3 text-sm sm:flex sm:flex-wrap">
			{(Object.keys(platformLabel) as (keyof typeof platformLabel)[]).map((platform) => (
				<div key={platform}>
					<dt className="text-ink-faint">{platformLabel[platform]}</dt>
					<dd className="mt-0.5">
						<SupportValue level={meta.platforms[platform]} />
					</dd>
				</div>
			))}
			<div>
				<dt className="text-ink-faint">API status</dt>
				<dd className="mt-0.5">
					<Link
						href="/concepts/#status-levels"
						className="text-ink underline decoration-ink-faint underline-offset-3"
					>
						{statusLabel[meta.status]}
					</Link>
				</dd>
			</div>
		</dl>
	);
}

export async function highlight(code: string, lang: string) {
	return codeToHtml(code, {
		lang,
		themes: { dark: chainDark, light: chainLight },
		defaultColor: false
	});
}

/** The capability's contract.ts, verbatim, so the reference is the real type definitions. */
export async function ContractSource({ name }: Readonly<{ name: string }>) {
	const html = await highlight(readContractSource(name), 'ts');
	return (
		<figure className="my-5">
			<figcaption
				className={clsx(
					'bg-raised',
					'border border-b-0 border-line rounded-t-[10px]',
					'text-ink-muted font-mono text-xs',
					'px-4.5 py-2'
				)}
			>
				capabilities/{name}/contract.ts
			</figcaption>
			<div className="[&_pre]:rounded-t-none" dangerouslySetInnerHTML={{ __html: html }} />
		</figure>
	);
}

const capabilityPages: Record<
	string,
	{ title: string; api: string; href: string; summary: string }
> = {
	platform: {
		title: 'Platform',
		api: 'desktop.platform',
		href: '/capabilities/platform/',
		summary: 'OS, CPU architecture, and runtime version.'
	},
	storage: {
		title: 'Storage',
		api: 'desktop.storage',
		href: '/capabilities/storage/',
		summary: "The app's own SQLite database, with migrations."
	},
	files: {
		title: 'Files',
		api: 'desktop.files',
		href: '/capabilities/files/',
		summary: 'Store and show binary files by an opaque reference.'
	},
	http: {
		title: 'Http',
		api: 'desktop.http',
		href: '/capabilities/http/',
		summary: 'Requests to any origin from native code, free of CORS.'
	},
	'agent-server': {
		title: 'Agent server',
		api: 'desktop.agentServer',
		href: '/capabilities/agent-server/',
		summary: 'A localhost HTTP endpoint external agents can call.'
	},
	'process-runner': {
		title: 'Process runner',
		api: 'desktop.processRunner',
		href: '/capabilities/process-runner/',
		summary: 'Run a program and stream its output live.'
	},
	folders: {
		title: 'Folders',
		api: 'desktop.folders',
		href: '/capabilities/folders/',
		summary: 'Real files in folders the user chose.'
	},
	terminal: {
		title: 'Terminal',
		api: 'desktop.terminal',
		href: '/capabilities/terminal/',
		summary: 'Interactive programs that survive a reload.'
	},
	ports: {
		title: 'Ports',
		api: 'desktop.ports',
		href: '/capabilities/ports/',
		summary: 'Whether a local TCP port is free.'
	},
	attention: {
		title: 'Attention',
		api: 'desktop.attention',
		href: '/capabilities/attention/',
		summary: 'Notifications, focus, and a Dock bounce.'
	},
	'page-zoom': {
		title: 'Page zoom',
		api: 'desktop.pageZoom',
		href: '/capabilities/page-zoom/',
		summary: 'Browser-style zoom with real reflow.'
	},
	'keep-awake': {
		title: 'Keep awake',
		api: 'desktop.keepAwake',
		href: '/capabilities/keep-awake/',
		summary: 'Stop idle sleep while your app works.'
	},
	clipboard: {
		title: 'Clipboard',
		api: 'desktop.clipboard',
		href: '/capabilities/clipboard/',
		summary: "Read the clipboard's text or image."
	},
	credentials: {
		title: 'Credentials',
		api: 'desktop.credentials',
		href: '/capabilities/credentials/',
		summary: 'Keep passwords in the OS credential store.'
	},
	documents: {
		title: 'Documents',
		api: 'desktop.documents',
		href: '/capabilities/documents/',
		summary: "Open your app's own document types from the OS."
	},
	'sql-server': {
		title: 'SQL Server',
		api: 'desktop.sqlServer',
		href: '/capabilities/sql-server/',
		summary: 'Connect to SQL Server and stream query results.'
	},
	window: {
		title: 'Window',
		api: 'desktop.window',
		href: '/capabilities/window/',
		summary:
			"The app window's title bar, buttons, colours, size and first appearance, drag regions, insets, and extra windows."
	},
	shortcuts: {
		title: 'Shortcuts',
		api: 'desktop.shortcuts',
		href: '/capabilities/shortcuts/',
		summary:
			'The undo, redo, save and select-all shortcuts delivered to your app, with text fields left alone.'
	},
	browser: {
		title: 'Browser',
		api: 'desktop.browser',
		href: '/capabilities/browser/',
		summary:
			'A separate browser window with its own persistent sign-in, toolbar buttons, page reading and session fetch.'
	},
	'browser-view': {
		title: 'Browser view',
		api: 'desktop.browserView',
		href: '/capabilities/browser-view/',
		summary:
			"Websites embedded in the app's own window, with navigation, new windows, request rules and page scripts decided by the app."
	},
	share: {
		title: 'Share',
		api: 'desktop.share',
		href: '/capabilities/share/',
		summary: "The system share menu for the app's files."
	},
	pdf: {
		title: 'PDF',
		api: 'desktop.pdf',
		href: '/capabilities/pdf/',
		summary: 'Render HTML into a paginated PDF file.'
	},
	updates: {
		title: 'Updates',
		api: 'desktop.updates',
		href: '/capabilities/updates/',
		summary: 'A built app updating itself from a signed feed.'
	},
	packages: {
		title: 'Packages',
		api: 'desktop.packages',
		href: '/capabilities/packages/',
		summary: 'Download, verify and unpack archives the app runs from.'
	},
	'media-tools': {
		title: 'Media tools',
		api: 'desktop.mediaTools',
		href: '/capabilities/media-tools/',
		summary: 'Run bundled ffmpeg and ffprobe, with nothing for the user to install.'
	},
	microphone: {
		title: 'Microphone',
		api: 'chain.permissions.microphone',
		href: '/capabilities/microphone/',
		summary: 'Webview microphone recording, enabled by a package.json setting.'
	},
	'audio-recorder': {
		title: 'Audio recorder',
		api: 'desktop.audioRecorder',
		href: '/capabilities/audio-recorder/',
		summary: "Record the microphone, the computer's sound, or both to a file."
	},
	vision: {
		title: 'Vision',
		api: 'desktop.vision',
		href: '/capabilities/vision/',
		summary: 'On-device text recognition and people masks for an image.'
	},
	speech: {
		title: 'Speech',
		api: 'desktop.speech',
		href: '/capabilities/speech/',
		summary: 'On-device transcription of audio and video files.'
	},
	models: {
		title: 'Models',
		api: 'desktop.models',
		href: '/capabilities/models/',
		summary: 'Download, verify and remove the model files other capabilities run.'
	},
	tts: {
		title: 'Text to speech',
		api: 'desktop.tts',
		href: '/capabilities/tts/',
		summary: 'On-device text-to-speech with downloaded voice models; GPL-3.0 opt-in.'
	},
	embeddings: {
		title: 'Embeddings',
		api: 'desktop.embeddings',
		href: '/capabilities/embeddings/',
		summary: 'On-device sentence embeddings from downloaded models.'
	}
};

const capabilityOrder = [
	'platform',
	'storage',
	'files',
	'http',
	'agent-server',
	'process-runner',
	'folders',
	'terminal',
	'ports',
	'attention',
	'page-zoom',
	'keep-awake',
	'clipboard',
	'credentials',
	'documents',
	'sql-server',
	'window',
	'shortcuts',
	'browser',
	'browser-view',
	'share',
	'pdf',
	'updates',
	'packages',
	'media-tools',
	'microphone',
	'audio-recorder',
	'vision',
	'speech',
	'models',
	'tts',
	'embeddings'
];

/** Every capability with its macOS/Windows/Linux support, one row each. */
export function CapabilityTable() {
	const names = capabilityNames().sort(
		(a, b) => capabilityOrder.indexOf(a) - capabilityOrder.indexOf(b)
	);
	return (
		<div className="not-prose my-6 overflow-x-auto">
			<table className="w-full min-w-160 border-collapse text-left text-sm">
				<thead>
					<tr className="border-b border-line text-ink-faint">
						<th className="py-2 pr-4 font-medium">Capability</th>
						<th className="py-2 pr-4 font-medium">What it does</th>
						<th className="py-2 pr-4 font-medium">macOS</th>
						<th className="py-2 pr-4 font-medium">Windows</th>
						<th className="py-2 font-medium">Linux</th>
					</tr>
				</thead>
				<tbody>
					{names.map((name) => {
						const meta = readCapability(name);
						const page = capabilityPages[name];
						return (
							<tr key={name} className="border-b border-line align-top">
								<td className="py-3 pr-4">
									{page ? (
										<Link href={page.href} className="font-medium text-ink hover:text-link">
											{page.title}
										</Link>
									) : (
										<span className="font-medium">{name}</span>
									)}
									<code className="mt-0.5 block font-mono text-ink-faint text-xs">{page?.api}</code>
								</td>
								<td className="py-3 pr-4 text-ink-muted">{page?.summary ?? meta.description}</td>
								<td className="py-3 pr-4 whitespace-nowrap">
									<SupportValue level={meta.platforms.macos} />
								</td>
								<td className="py-3 pr-4 whitespace-nowrap">
									<SupportValue level={meta.platforms.windows} />
								</td>
								<td className="py-3 whitespace-nowrap">
									<SupportValue level={meta.platforms.linux} />
								</td>
							</tr>
						);
					})}
				</tbody>
			</table>
		</div>
	);
}
