# Speech Capability — Contract

## What this is

On-device transcription of a recording the app already stored with
`desktop.files`, audio or video. Requested by mneme (request 19, Phase 17
"Speech-to-Text"; video files and Opus in request 39, Phase 42 "Import
Anything"). **Audio never leaves the machine** — there is no
server fallback, ever, including when the on-device path is unavailable.

## `desktop.speech.transcribe(source, options?, onProgress?)`

```
transcribe(
  source: string | { path: string },        // a desktop.files reference, or a path under a desktop.folders grant
  options?: { locale?; engine?; words?: boolean; range?: { fromMs; toMs }; vocabulary?: string[] },  // locale: BCP-47; default = system locale
  onProgress?: (fraction: number) => void,  // 0–1, best effort
): Promise<{ text; segments: { startMs; endMs; text }[]; words?: { text; startMs; endMs }[]; locale; engine; vocabularyApplied? }>
```

### A file where the user left it: `{ path }`

Chronos (request 03) transcribes a multi-GB video it must not copy. A
string is a `desktop.files` reference, as before. `{ path }` is an absolute
path checked like `desktop.folders.readBytes`: inside a grant, including
`appFolder("data")` and `appFolder("temp")` (so a 16 kHz mono WAV the app
extracted with ffmpeg into `temp` works), else `NOT_GRANTED`; a missing file
is `NOT_FOUND`. The file is read in place and never copied.

### `options.words` — word times

`words: true` adds `words`: every recognized word in order, with `startMs`
and `endMs` as offsets from the start of the file, so a cut can land on a
word boundary. `segments` is still returned. Without `words`, the key is
absent. The OS engine reports word times on every macOS it runs on. An
installed-model `engine` doesn't yet (sherpa-onnx's offline recognizers give
no word times for Whisper-family models), so `words: true` with an `engine`
rejects `UNSUPPORTED` and the message says so. An app that needs words on
every machine uses the OS engine.

### `options.range` — only part of the file

`range: { fromMs, toMs }` transcribes just that window, so inspecting a
few seconds doesn't redo the file. `toMs` must be greater than `fromMs`
(`INVALID_ARGUMENT`), and `toMs` past the end is fine. Every time in the
result (segments and words) is still an offset from the start of the file,
not from `fromMs`. The sound before `fromMs` is decoded and skipped, so
reaching a late range costs decoding time, not recognition time. Words cut
by the window's edges may be missing or partial. `onProgress` covers the
window.

### `options.vocabulary` — words to favour

Requested by lazify-chain (request 35): its voice assistant heard "cloud"
for Claude and "lazy by chain" for lazify-chain. `vocabulary` is a list of
words and phrases the app expects, such as product, project and people's
names, written the way they should appear in the text. The recognizer
favours them; it is a hint, not a guarantee, and a phrase that sounds
nothing like the audio is not forced in.

- At most 100 phrases, each 1 to 100 characters and not blank, else
  `INVALID_ARGUMENT`. An empty list is the same as no list.
- `vocabularyApplied` in the result is present exactly when a non-empty
  list was given: `true` if the recognizer that ran was given the list,
  `false` if it can't take one and ignored it. A list is never an error
  because an engine can't use it, so an app keeps its own correction step
  for the `false` case.
- **The OS engine applies it** (`true`). On macOS 26 that means a
  different on-device recognizer than the one used without a list, because
  only that one can be biased. It is the same locale and still never
  leaves the machine, but its text differs: fewer commas and full stops,
  numbers written as digits ("12%"), and ordinary words can come out
  differently, so `segments` break at pauses more than at sentence ends.
  It also needs cleaner sound: heavily compressed audio that the default
  recognizer still reads can come back cut short. Pass a list for audio
  where the names matter (a spoken command), not for every recording.
  A locale that recognizer lacks falls back to the default one, `false`.
- **An installed-model `engine` ignores it** (`false`) for now.
- `words` and `range` work with a list as without.

### `engine` in the result

`engine` says what produced the text, so an app can store it with a cached
transcript and decide when to redo it: `{ kind: "system" }` for the OS
recognizer, `{ kind: "model", modelId }` for an installed model. The OS
engine's own version isn't reported; an app that wants to redo a transcript
after an OS update stores the OS version itself.

- Input: an audio file, or a video file's first sound track — with every
  engine, at least:

  | Container                               | Sound              |
  | --------------------------------------- | ------------------ |
  | MP4, MOV, M4V (video), m4a              | AAC                |
  | WebM, Matroska (`.mkv`), audio or video | Opus, Vorbis       |
  | Ogg (`.opus`, `.ogg`)                   | Opus, Vorbis       |
  | mp3, wav, flac, caf, aiff               | their usual codecs |

  `MediaRecorder`'s `audio/mp4` AAC (request 18) and its WebM/Opus both
  work. The OS engine also takes anything else the OS can decode. The
  picture is ignored; only the sound is read. A reference, not bytes: an
  hour of audio shouldn't cross IPC.

- Handles long recordings. An hour of speech takes about a minute on
  Apple Silicon, and timestamps are continuous from the start of the file.
- `text` — the whole transcript, punctuated, sentences joined by spaces.
- `segments` — phrase-sized pieces in order: a new one starts at a pause
  of 0.8 s or more, at a sentence end once the segment is 3 s long, and
  no segment runs past 15 s. `startMs`/`endMs` are offsets from the start
  of the file, video files included (a sound track that starts late keeps
  its offset).
- `locale` — the BCP-47 locale actually used (a requested `"en"` may come
  back as `"en-US"`).
- `onProgress` is called with growing fractions and a final `1`, over
  the length of the sound, for video files as for audio. Fractions are
  estimates; they may jump. A file that doesn't state its length
  (browser-recorded WebM often doesn't) is measured by how much of it
  has been read.
- Audio with no speech resolves `{ text: "", segments: [] }`.
- One transcription per app at a time.

The first use of a locale may download its on-device model (macOS 26),
which needs a network connection once; after that it's offline.

### `options.engine` — an installed model instead of the OS engine

```
engine: {
  modelId: string;                     // installed with desktop.models
  config: AsrModelConfig;              // family + relative file names
  vad: { modelId: string; model: string };  // Silero VAD, its own model
}
```

Runs sherpa-onnx (compiled into the app) over the file: decode its first
sound track (the containers and codecs in the table above), resample to
16 kHz, cut speech with the VAD, recognize each piece. Same `Transcript` shape;
`segments` are the speech pieces. Works on every OS the engine is built
for, including Windows. `cancel()` and the one-at-a-time rule apply
unchanged. `locale` picks the language for Whisper/SenseVoice (first
subtag); the returned `locale` is the one passed in, else the config's
`language`, else `"und"`. A missing model or file rejects `NOT_FOUND`; a
model whose files don't match its `type` rejects `NATIVE_FAILURE`.
Model families: `whisper`, `sense-voice`, `moonshine` (v1 or v2 layout),
`paraformer`, `transducer`, `nemo-ctc`.

## `desktop.speech.cancel()`

Stops the running transcription; its `transcribe` promise rejects
`CANCELLED`. Resolves immediately, and does nothing when none is running.

## `desktop.speech.locales()`

The BCP-47 locales `transcribe` accepts on this machine. On macOS 26
that's every locale with an on-device model, installed or downloadable
(30 on macOS 26.6). Before macOS 26, only locales whose model is already
installed.

## Errors (`ChainErrorCode`)

- `NOT_FOUND` — `reference` isn't a stored file, or the `engine`'s model
  or one of its files isn't installed, or **the file has no sound track**
  (a video without sound; the message says "the file has no sound track").
  This is how an app tells "nothing to transcribe" from an unreadable file,
  which is `NATIVE_FAILURE`.
- `NOT_GRANTED` — a `{ path }` outside every `desktop.folders` grant.
- `INVALID_ARGUMENT` — an `engine` file name that isn't a plain relative
  path, a `range` that doesn't end after it starts, a `vocabulary` with
  more than 100 phrases or a blank or over-long one, or a call giving both
  a reference and a path.
- `UNAVAILABLE` — another transcription is running.
- `UNSUPPORTED` — no on-device model exists for the locale (the message
  names it), or the platform has no built-in engine and no `engine` was
  given (Windows/Linux), or the call ran outside a Chain app.
- `PERMISSION_DENIED` — before macOS 26 only: the user refused speech
  recognition, or Siri & Dictation is off (the message says which setting).
- `CANCELLED` — after `cancel()`.
- `NATIVE_FAILURE` — anything else, such as a file that isn't audio or
  video, or a sound track in a codec neither the OS nor Chain decodes.

## Declaring speech recognition

macOS 26's SpeechAnalyzer needs no permission prompt. The fallback for
older macOS does, so apps that support it declare it next to
`microphone`:

```json
"chain": { "permissions": { "speechRecognition": "Mneme transcribes your recordings on this Mac." } }
```

That emits `NSSpeechRecognitionUsageDescription` (see
`agent-docs/framework/command/README.md`, "App permissions").

## Non-goals

- No live microphone transcription. That's a different, streaming API;
  add it when an app needs it.
- No weights per vocabulary phrase, no pronunciations, no trained custom
  language model, and no vocabulary remembered between calls.
- No speaker labels, alternatives or confidence. Word times only from the OS engine (see `options.words`).
- No cloud recognition, ever.
- No translation or summarizing — apps do that on the text.
- No extracting a video's sound to its own file, and no reading text
  shown in the picture (that's `desktop.vision` on a frame the app grabs).
