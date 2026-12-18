# Speech capability

## How it works

`desktop.speech.transcribe(reference, options, onProgress)` generates a
call id, listens for `chain://speech-progress` events carrying it, then
invokes `speech_transcribe` (`templates/lib.rs`). That resolves the
reference to a path through `files.process_path` (`NOT_FOUND` if absent)
and runs `chain_core::speech::transcribe` on a blocking thread.

`crates/core/src/speech.rs` allows one run at a time, then:

- **macOS 26+**: calls the Swift bridge `crates/core/swift/ChainSpeech.swift`,
  compiled into a static library by `crates/core/build.rs`. It runs
  SpeechAnalyzer + SpeechTranscriber over the file (downloading the
  locale's model through `AssetInventory` if needed) and returns
  per-token timings as JSON through C callbacks.
- **Older macOS**: `SFSpeechRecognizer` with `requiresOnDeviceRecognition`
  through objc2 (needs authorization and Siri & Dictation on).

Both backends produce tokens with times, which `group_words` turns into
phrase segments.

**Vocabulary (request 35).** A `vocabulary` list makes the macOS 26 bridge
run DictationTranscriber instead of SpeechTranscriber, with the list as the
analyzer's contextual strings, because SpeechTranscriber ignores them. On
older macOS it becomes the request's `contextualStrings`. Installed models
ignore it. The result's `vocabularyApplied` says which happened.

**Video files and Opus (request 39).** Before either backend runs,
`Input::of` asks AVFoundation to open the file. When it can (MP4/MOV/M4V
AAC, and Ogg Opus on macOS 26), the backend reads the file itself. When it
can't (WebM, Matroska) the file goes through `crates/core/src/sound.rs`
instead. symphonia demuxes it and picks the first track with a sample
rate (video tracks have none). It decodes with symphonia, or with the
pure-Rust `opus-decoder` straight to 16 kHz for Opus. SpeechAnalyzer
pulls those samples through `chain_speech_analyzer_transcribe_samples`,
one 8192-frame chunk at a time. The legacy backend appends them to an
`SFSpeechAudioBufferRecognitionRequest`. A file with no sound track is
`SpeechError::NotFound` → `NOT_FOUND`. The `engine` (sherpa) path always
decodes through `sound.rs`.

The Swift bridge links Swift Concurrency, which is why apps get a
`build.rs` adding an `/usr/lib/swift` rpath and a macOS 12 minimum (both
from `chain update`).

## How to use it

```ts
const transcript = await desktop.speech.transcribe(recordingReference, { locale: 'en-US' }, (f) =>
	setProgress(f)
);
// Cancel button:
await desktop.speech.cancel(); // the transcribe() above rejects CANCELLED

// A video where the user left it (a desktop.folders grant), word times, and
// just 30–45 s. Times in the result still count from the start of the file.
const part = await desktop.speech.transcribe(
	{ path: video.path },
	{ words: true, range: { fromMs: 30_000, toMs: 45_000 } }
);
part.words?.[0]; // { text, startMs, endMs }
part.engine; // { kind: "system" } or { kind: "model", modelId }
```

## Files to check

- `capabilities/speech/contract.ts` — TS types.
- `crates/core/src/speech.rs` — dispatch, one-at-a-time guard, cancel, legacy backend, segment grouping (+ tests).
- `crates/core/swift/ChainSpeech.swift` — the SpeechAnalyzer bridge (C ABI, JSON payloads; `SampleSource` for decoded sound).
- `crates/core/src/sound.rs` — first-sound-track decoding for video/Opus and for the `engine` path (+ tests over `crates/core/tests/fixtures/speech/`).
- `crates/core/build.rs` — compiles the Swift file; link search order matters (see research/MACOS.md).
- `packages/cli/templates/lib.rs` — `speech_transcribe`/`speech_cancel`/`speech_locales`.
- `packages/cli/templates/build.rs` — the app's `/usr/lib/swift` rpath.
- `packages/sdk/src/speech.ts` — SDK wrapper, progress listener, error mapping.
