// The one ordered list of docs pages. The sidebar, previous/next links,
// and search all read it, so a page added here shows up in all three.

export interface NavPage {
	title: string;
	href: string;
	description: string;
}

export interface NavSection {
	title: string;
	pages: NavPage[];
}

export const nav: NavSection[] = [
	{
		title: 'Start here',
		pages: [
			{
				title: 'Getting started',
				href: '/getting-started/',
				description: 'Install the CLI, create an app, run it, and make your first SDK call.'
			},
			{
				title: 'How Chain works',
				href: '/architecture/',
				description: 'The layers a call passes through, and what each one is responsible for.'
			},
			{
				title: 'Core concepts',
				href: '/concepts/',
				description: 'Capabilities, normalized errors, capability detection, and status levels.'
			},
			{
				title: 'App settings',
				href: '/settings/',
				description: 'Every setting an app declares under "chain" in package.json.'
			}
		]
	},
	{
		title: 'Capabilities',
		pages: [
			{
				title: 'Overview',
				href: '/capabilities/',
				description: "Every capability, what it's for, and where it runs today."
			},
			{
				title: 'Platform',
				href: '/capabilities/platform/',
				description: 'desktop.platform — the OS, CPU architecture, and runtime version.'
			},
			{
				title: 'Storage',
				href: '/capabilities/storage/',
				description: "desktop.storage — an app's own SQLite database: migrate, query, execute."
			},
			{
				title: 'Files',
				href: '/capabilities/files/',
				description:
					'desktop.files — store bytes under an opaque reference and show them in the UI.'
			},
			{
				title: 'Http',
				href: '/capabilities/http/',
				description:
					'desktop.http — call any site or API, axios-style, without CORS getting in the way.'
			},
			{
				title: 'Agent server',
				href: '/capabilities/agent-server/',
				description: 'desktop.agentServer — a localhost HTTP endpoint that AI agents can call into.'
			},
			{
				title: 'Process runner',
				href: '/capabilities/process-runner/',
				description: 'desktop.processRunner — run a program and stream its output as it prints.'
			},
			{
				title: 'Folders',
				href: '/capabilities/folders/',
				description: 'desktop.folders — work with real files in folders the user chose.'
			},
			{
				title: 'Terminal',
				href: '/capabilities/terminal/',
				description:
					'desktop.terminal — interactive programs in a real terminal that survive a reload.'
			},
			{
				title: 'Ports',
				href: '/capabilities/ports/',
				description: 'desktop.ports — check whether a local TCP port is free.'
			},
			{
				title: 'Attention',
				href: '/capabilities/attention/',
				description:
					'desktop.attention — notify the user and bounce the Dock while the app is in the background.'
			},
			{
				title: 'Page zoom',
				href: '/capabilities/page-zoom/',
				description: 'desktop.pageZoom — zoom the page like a browser, with real reflow.'
			},
			{
				title: 'Keep awake',
				href: '/capabilities/keep-awake/',
				description: 'desktop.keepAwake — stop the computer sleeping while your app works.'
			},
			{
				title: 'Clipboard',
				href: '/capabilities/clipboard/',
				description: 'desktop.clipboard — read the text or image on the system clipboard.'
			},
			{
				title: 'Credentials',
				href: '/capabilities/credentials/',
				description: 'desktop.credentials — keep short text secrets in the OS credential store.'
			},
			{
				title: 'Documents',
				href: '/capabilities/documents/',
				description: 'desktop.documents — declare document types the OS opens in your app.'
			},
			{
				title: 'SQL Server',
				href: '/capabilities/sql-server/',
				description:
					'desktop.sqlServer — connect to SQL Server and stream query results as ordered events.'
			},
			{
				title: 'Window',
				href: '/capabilities/window/',
				description:
					'desktop.window — title bar, window buttons, colours, first appearance and extra windows.'
			},
			{
				title: 'Shortcuts',
				href: '/capabilities/shortcuts/',
				description: 'desktop.shortcuts — handle undo, redo, save and select all in your own app.'
			},
			{
				title: 'Browser',
				href: '/capabilities/browser/',
				description:
					'desktop.browser — a separate signed-in browser window your app controls and reads.'
			},
			{
				title: 'Browser view',
				href: '/capabilities/browser-view/',
				description: "desktop.browserView — other websites inside your app's window, placed by you."
			},
			{
				title: 'Share',
				href: '/capabilities/share/',
				description: 'desktop.share — open the system share menu for files your app owns.'
			},
			{
				title: 'PDF',
				href: '/capabilities/pdf/',
				description:
					"desktop.pdf — render an HTML document into a paginated PDF in your app's files."
			},
			{
				title: 'Updates',
				href: '/capabilities/updates/',
				description: 'desktop.updates — let a built app update itself from a signed public feed.'
			},
			{
				title: 'Packages',
				href: '/capabilities/packages/',
				description: 'desktop.packages — download, verify and unpack archives your app runs from.'
			},
			{
				title: 'Media tools',
				href: '/capabilities/media-tools/',
				description: 'desktop.mediaTools — run the ffmpeg and ffprobe that ship inside your app.'
			},
			{
				title: 'Microphone',
				href: '/capabilities/microphone/',
				description:
					'chain.permissions.microphone — getUserMedia and MediaRecorder in the webview, enabled by one package.json setting.'
			},
			{
				title: 'Audio recorder',
				href: '/capabilities/audio-recorder/',
				description: "desktop.audioRecorder — record the microphone, the computer's sound, or both."
			},
			{
				title: 'Vision',
				href: '/capabilities/vision/',
				description:
					'desktop.vision — read text, tables and lists in an image, and find the people in it.'
			},
			{
				title: 'Speech',
				href: '/capabilities/speech/',
				description: 'desktop.speech — transcribe audio and video files on the device.'
			},
			{
				title: 'Models',
				href: '/capabilities/models/',
				description: 'desktop.models — download, verify, list and remove on-device model files.'
			},
			{
				title: 'Text to speech',
				href: '/capabilities/tts/',
				description:
					'desktop.tts — speak text on the device with downloaded voices (GPL-3.0 opt-in).'
			},
			{
				title: 'Embeddings',
				href: '/capabilities/embeddings/',
				description:
					'desktop.embeddings — turn text into vectors on the device, for search by meaning.'
			}
		]
	},
	{
		title: 'CLI',
		pages: [
			{
				title: 'Overview',
				href: '/cli/',
				description: 'Every chain command at a glance.'
			},
			{
				title: 'chain init',
				href: '/cli/init/',
				description: 'Create a new Chain app with React, routing, Tailwind, and the SDK wired up.'
			},
			{
				title: 'chain dev',
				href: '/cli/dev/',
				description: 'Run the app with hot reload and condensed, readable output.'
			},
			{
				title: 'chain build',
				href: '/cli/build/',
				description: 'Produce a release build and installer for the current OS.'
			},
			{
				title: 'chain update',
				href: '/cli/update/',
				description: 'Pull framework updates into an existing app without losing your edits.'
			},
			{
				title: 'chain inspect',
				href: '/cli/inspect/',
				description: 'Drive a running dev window from the terminal: eval, click, read, screenshot.'
			},
			{
				title: 'chain migration',
				href: '/cli/migration/',
				description: 'Generate migrations from your schema classes, like dotnet ef migrations.'
			},
			{
				title: 'chain database',
				href: '/cli/database/',
				description: 'Apply or revert migrations, and adopt hand-written ones.'
			},
			{
				title: 'chain updates',
				href: '/cli/updates/',
				description: "Make the key pair that signs your app's updates."
			},
			{
				title: 'chain clean',
				href: '/cli/clean/',
				description: 'Free the disk space used by native build caches.'
			},
			{
				title: 'chain doctor',
				href: '/cli/doctor/',
				description: 'Check for, and optionally install, the Rust toolchain.'
			}
		]
	},
	{
		title: 'Project',
		pages: [
			{
				title: 'Contributing',
				href: '/contributing/',
				description: 'How new capabilities get proposed and built.'
			}
		]
	}
];

export const allPages: NavPage[] = nav.flatMap((section) => section.pages);
