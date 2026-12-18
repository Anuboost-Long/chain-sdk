# Speech Capability — Agent Memory

Scope: `desktop.speech.transcribe(reference, {locale}, onProgress)`,
`cancel()`, `locales()`. Requested by mneme
(`docs/chain-sdk-requests/19-speech-transcription.md` in the mneme repo)
for Phase 17.

## What's already decided

- **SpeechAnalyzer through a Swift bridge on macOS 26+.** It's Swift-only
  (no ObjC surface), so this is chain-core's first Swift code. It's worth
  it: unlike `SFSpeechRecognizer` it works with Siri & Dictation off, needs
  no permission prompt, downloads models itself, and handles long-form
  audio (60 min in 51 s). `SFSpeechRecognizer` on-device stays as the
  pre-26 fallback; it failed here with "Siri and Dictation are disabled".
- **Never server recognition**: the legacy path always sets
  `requiresOnDeviceRecognition`; SpeechAnalyzer is on-device by design.
- **C ABI + JSON across the Swift boundary**, callbacks with a leaked
  `Sender` as context (freed by Rust after the finish callback). Never
  Swift or Foundation objects.
- **Linking**: `build.rs` puts `<SDK>/usr/lib/swift` before the toolchain
  runtime path. Even so, an app binary targeting < macOS 12 (Rust's
  default 11.0; `tauri dev` never sets a target) links
  `libswift_Concurrency` by `@rpath`. Hence the app template `build.rs`
  (rpath `/usr/lib/swift`) and `minimumSystemVersion: 12.0`. A library's
  build script can't add rpaths for its dependents.
- **Segments are grouped in Rust** from token timings, so both backends
  segment the same way.
- One run at a time (`RunningGuard`); `cancel()` sets a flag so a cancel
  that races the task's creation still lands.

## Status

- [x] macOS 26.6 (Apple Silicon), SpeechAnalyzer path: probe `.app` and end to
      end through `desktop.speech` in `apps/playground` — short lecture exact
      with 3 segments and 33 progress callbacks; 59.9 min lecture in 51 s,
      746 segments, continuous to 3591.5 s; second call `UNAVAILABLE`;
      `cancel()` → `CANCELLED`; missing reference `NOT_FOUND`; `tlh-XX`
      `UNSUPPORTED`; a real `MediaRecorder` AAC recording from request 18
      transcribed.
- [~] Legacy `SFSpeechRecognizer` path: authorization prompt and the
  "Dictation disabled" error observed; a successful transcription on
  pre-26 macOS isn't verified (no such machine here).
- [x] Video files and Opus (request 39), macOS 26.6, 6 Oct 2026. In
      `cargo test`, with CHAIN_TEST_SYSTEM_SPEECH and
      CHAIN_TEST_SPEECH_MODELS=<app models dir> set, the same sentence was
      transcribed word for word from MP4/MOV/M4V AAC, WebM/MKV Opus, a
      duration-less browser WebM and Ogg .opus/.ogg, on the system engine
      and on whisper-base. A silent MP4 is `NOT_FOUND` on both. A 20-min
      WebM took 11.5 s, with paced progress and timestamps continuous to
      1183 s. Cancelling the decoded path mid-run is clean. The same was
      run end to end through `desktop.speech` in the playground.
- [~] Legacy path with decoded sound (`SFSpeechAudioBufferRecognitionRequest`):
  compiled, not run (no pre-26 Mac).
- [ ] Model download from scratch (en-US was already installed here).
- [ ] Windows: deliberately `UNSUPPORTED` — WinRT speech can't take a file;
      options in research/WINDOWS.md.
- [ ] Contract tests under `capabilities/speech/tests/`.

## Chronos request 03 (granted files, word times, ranges)

- `transcribe` takes `string | { path }`. A path goes through
  `Folders::readable_file`, the same check as `folders.readBytes`, so it
  covers `appFolder("temp")` too. Never copied.
- A `range` is a window on `crate::sound::Sound` (`Sound::window`), shared by the
  OS engine's decoded path and sherpa; times are shifted back to file
  offsets after (`shift_times`). A range always takes the decoded path on
  macOS, never `AVAudioFile`.
- Word times come from the OS engine's own words (the same ones `group_words`
  uses). An installed model with `words: true` is `UNSUPPORTED`, because
  sherpa-onnx's Whisper-family offline recognizers give none.
- `engine` is `system` or `model { modelId }`; the template passes the model id
  through `sherpa::Engine::model_id`.
- Verified on macOS (OS engine, real fixture): word times and a 1.0–3.3 s range
  come back as file offsets, and `words` absent when not asked. Run those tests
  with `CHAIN_TEST_SYSTEM_SPEECH=1 cargo test -p chain-core speech::tests::system -- --test-threads=1`.
- [x] Verified in a real dev window by chronos (5 Dec 2026): `transcribe({ path }, { words: true })`
      on a granted 2.42 GB MP4 gave 4 segments, 26 words, engine `system`,
      locale `en-ZA`; with `range: { fromMs: 0, toMs: 20000 }` the times were
      file offsets.
- [ ] Not verified: `cancel()` mid-run on a granted path, a silent video by
      path, a model engine with a `range`, a 16 kHz WAV in `appFolder("temp")`,
      the pre-macOS-26 path with a range.
- [ ] Word times for installed models, if sherpa-onnx gains them.

## Lazify request 35 (vocabulary hints)

- `vocabulary` on `transcribe`, `vocabularyApplied` in the result. Checked
  in `Options::checked_vocabulary` (100 phrases, 100 characters each).
- **macOS 26: a list switches SpeechTranscriber to DictationTranscriber.**
  SpeechTranscriber ignores `contextualStrings` (measured, research/MACOS.md);
  don't "simplify" this back to one transcriber. The list crosses to Swift
  as a JSON string. Both transcribers share `collect` in ChainSpeech.swift.
- Installed models report `vocabularyApplied: false`. Transducer hotwords
  would need `modified_beam_search`; not built, nobody asked.
- [x] macOS 27.0.1, OS engine, `cargo test` with CHAIN_TEST_SYSTEM_SPEECH
      (`system_engine_favours_a_vocabulary`, fixture `names.m4a`): none of
      five invented names without the list, at least four with it, on both
      the file path and the decoded path (a `range`), with word times.
- [ ] Not verified: a real voice, the pre-26 `contextualStrings` path, a
      first download of the dictation model, a locale only
      SpeechTranscriber has, lazify-chain itself.
- [ ] `listen()` (request 32, draft) should take the same `vocabulary`
      when it is built; Lazify's assistant is the app that needs both.
