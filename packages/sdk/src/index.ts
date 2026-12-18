import { agentServer } from './agent-server';
import { attention } from './attention';
import { audioRecorder } from './audio-recorder';
import { browser } from './browser';
import { browserView } from './browser-view';
import { clipboard } from './clipboard';
import { credentials } from './credentials';
import { documents } from './documents';
import { embeddings } from './embeddings';
import { files } from './files';
import { folders } from './folders';
import { http } from './http';
import { keepAwake } from './keep-awake';
import { mediaTools } from './media-tools';
import { models } from './models';
import { packages } from './packages';
import { pageZoom } from './page-zoom';
import { pdf } from './pdf';
import { platform } from './platform';
import { ports } from './ports';
import { processRunner } from './process-runner';
import { share } from './share';
import { shortcuts } from './shortcuts';
import { speech } from './speech';
import { sqlServer } from './sql-server';
import { storage } from './storage';
import { terminal } from './terminal';
import { tts } from './tts';
import { updates } from './updates';
import { vision } from './vision';
import { appWindow } from './window';

/**
 * Public Chain SDK entry point. Applications import `desktop` from
 * "@chain/sdk" and never reach into Tauri, Rust, or native code directly.
 */
export const desktop = {
	platform,
	storage,
	files,
	folders,
	documents,
	http,
	agentServer,
	processRunner,
	terminal,
	ports,
	attention,
	pageZoom,
	clipboard,
	keepAwake,
	mediaTools,
	vision,
	speech,
	models,
	packages,
	tts,
	audioRecorder,
	browser,
	browserView,
	credentials,
	embeddings,
	window: appWindow,
	pdf,
	share,
	shortcuts,
	sqlServer,
	updates
};

export { sql } from './storage-table';
export type {
	AvailableUpdate,
	UpdateProgress,
	UpdatesApi,
	UpdatesStatus,
	UpdatesUnsubscribe,
	UpdatesUnsupportedReason
} from './contracts/updates';

export type { ChainError, ChainErrorCode } from './errors';
export type { PlatformInfo, ChainOs, ChainArch } from './contracts/platform';
export type { PortsApi } from './contracts/ports';
export type {
	AttentionApi,
	AttentionUnsubscribe,
	NotificationPermission,
	NotifyOptions,
	NotifyResult
} from './contracts/attention';
export type { PageZoomApi } from './contracts/page-zoom';
export type { ClipboardApi } from './contracts/clipboard';
export type { KeepAwakeApi, KeepAwakeOptions, KeepAwakeStatus } from './contracts/keep-awake';
export type {
	StorageApi,
	StorageScope,
	StorageTable,
	TableQuery,
	Migration,
	ExecuteResult,
	SqlFragment,
	Column,
	Filter,
	Values,
	OrderBy,
	Target
} from './contracts/storage';
export type {
	FilesApi,
	PickOptions,
	PickedFile,
	SaveOptions,
	SaveStream,
	SavedFile
} from './contracts/files';
export type {
	FoldersApi,
	FolderGrant,
	FolderAccess,
	FolderGrantSource,
	FolderDragEvent,
	FolderDragHandler,
	AppFolderKind,
	PickFoldersOptions,
	FolderEntry,
	FolderEntryKind,
	ListOptions,
	ReadTextOptions,
	ReadBytesOptions,
	PlayCheck,
	CanPlayOptions,
	DeleteOptions,
	WatchOptions,
	FolderChange,
	FolderChangeKind,
	FolderChangeHandler,
	FolderWatch,
	FoldersUnsubscribe
} from './contracts/folders';
export type {
	HttpApi,
	HttpResponse,
	HttpError,
	HttpRequestConfig,
	HttpMethod,
	HttpData,
	HttpParamValue
} from './contracts/http';
export type {
	AgentServerApi,
	AgentServerRequest,
	AgentServerResponse,
	AgentServerHandler,
	AgentServerHandlerResult,
	AgentServerDefer,
	AgentServerStream,
	AgentServerStreamCloseReason,
	AgentServerInfo
} from './contracts/agent-server';
export type {
	ProcessRunnerApi,
	ProcessArg,
	ProcessHandle,
	ProcessByteChunk,
	ProcessByteHandler,
	ProcessOutputChunk,
	ProcessOutputHandler,
	ProcessRunOptions,
	ProcessExit
} from './contracts/process-runner';
export type {
	TerminalApi,
	StartTerminalOptions,
	TerminalSession,
	TerminalExit,
	TerminalOutput,
	TerminalBacklog,
	TerminalOutputHandler,
	TerminalExitHandler,
	TerminalUnsubscribe
} from './contracts/terminal';
export type {
	VisionApi,
	RecognizeTextOptions,
	RecognizedText,
	RecognizedLine,
	TextBox,
	RecognizeDocumentOptions,
	RecognizedDocument,
	DocumentParagraph,
	RecognizedTable,
	TableCell,
	RecognizedList,
	SegmentPeopleOptions
} from './contracts/vision';
export type {
	SpeechApi,
	TranscribeOptions,
	TimeRange,
	SpeechSource,
	Transcript,
	TranscriptSegment,
	TranscriptWord,
	TranscriptEngine,
	SpeechEngine,
	AsrModelConfig
} from './contracts/speech';
export type {
	ModelsApi,
	ModelManifest,
	InstalledModel,
	ModelInstallProgress
} from './contracts/models';
export type {
	PackagesApi,
	PackageManifest,
	InstalledPackage,
	PackageInstallProgress
} from './contracts/packages';
export type {
	TtsApi,
	TtsModelConfig,
	TtsVoice,
	SynthesizeOptions,
	CompiledAudio,
	SegmentTiming
} from './contracts/tts';
export type {
	AudioRecorderApi,
	RecordingSource,
	RecordingAvailability,
	StartRecordingOptions,
	FinishedRecording,
	Microphone,
	MicrophoneTransport,
	MicrophoneChange,
	RecordingStarted
} from './contracts/audio-recorder';
export type {
	BrowserApi,
	BrowserAvailability,
	BrowserButton,
	BrowserButtonPress,
	BrowserClosed,
	BrowserFetchError,
	BrowserFetchOptions,
	BrowserFetchResponse,
	BrowserFrame,
	BrowserOpenOptions,
	BrowserPage,
	BrowserPageContent,
	BrowserSessionOptions,
	BrowserUnsubscribe
} from './contracts/browser';
export type {
	BrowserViewApi,
	BrowserViewAvailability,
	BrowserViewBounds,
	BrowserViewCutout,
	BrowserViewClosed,
	BrowserViewCrash,
	BrowserViewCreateOptions,
	BrowserViewFrame,
	BrowserViewFloating,
	BrowserViewFrameResult,
	BrowserViewInitiator,
	BrowserViewLoadFailure,
	BrowserViewLoadFailureReason,
	BrowserViewMessage,
	BrowserViewModifiers,
	BrowserViewMouseButton,
	BrowserViewNavigationKind,
	BrowserViewNavigationRequest,
	BrowserViewNewWindow,
	BrowserViewResourceType,
	BrowserViewRule,
	BrowserViewRuleAction,
	BrowserViewRuleList,
	BrowserViewRuleTrigger,
	BrowserViewScript,
	BrowserViewState,
	BrowserViewUnsubscribe,
	BrowserViewWindowFeatures
} from './contracts/browser-view';
export type {
	EmbeddingsApi,
	EmbeddingsAvailability,
	EmbeddingModel,
	EmbeddingModelConfig,
	EmbeddingPooling,
	EmbeddingInput,
	EmbedOptions,
	Embeddings,
	EmbeddedText,
	CountTokensOptions,
	TokenCounts
} from './contracts/embeddings';
export type {
	WindowApi,
	WindowAvailability,
	WindowOptions,
	OpenWindowOptions,
	WindowMessage,
	WindowStartupOptions,
	ShowWhen,
	WindowSize,
	TabFocus,
	FrameRate,
	WindowButtonsOptions,
	WindowButtonsPosition,
	WindowAppearance,
	WindowRect,
	WindowUnsubscribe,
	ResolvedWindowOptions,
	TitleBarInsets,
	TitleBarSize,
	TitleBarStyle
} from './contracts/window';
export type {
	PdfApi,
	PdfAvailability,
	RenderPdfOptions,
	RenderedPdf,
	PaperSize,
	PaperDimensions,
	PageOrientation,
	PageMargins,
	PageMarginText
} from './contracts/pdf';
export type {
	ShareApi,
	ShareAvailability,
	ShareOptions,
	ShareResult,
	ShareAnchor,
	SharedFile
} from './contracts/share';
export type {
	ShortcutsApi,
	ShortcutAction,
	ShortcutHandler,
	ShortcutsUnsubscribe
} from './contracts/shortcuts';
export type {
	MediaToolsApi,
	MediaToolName,
	MediaToolStatus,
	MediaToolUnavailableReason,
	MediaToolsNotice,
	MediaToolRunOptions,
	MediaToolOutputChunk,
	MediaToolByteChunk,
	MediaToolHandle,
	MediaToolExit
} from './contracts/media-tools';
export type {
	DocumentsApi,
	DocumentOpenHandler,
	DocumentsUnsubscribe,
	OpenedDocument
} from './contracts/documents';
export type { CredentialsApi } from './contracts/credentials';
export type {
	SqlServerApi,
	SqlServerAuthentication,
	SqlServerAuthenticationMode,
	SqlServerAuthenticationSupport,
	SqlServerColumn,
	SqlServerConnectionInfo,
	SqlServerConnectionSettings,
	SqlServerError,
	SqlServerErrorDetail,
	SqlServerQueryEvent,
	SqlServerQueryHandler,
	SqlServerQueryOptions,
	SqlServerTestResult,
	SqlValue
} from './contracts/sql-server';
