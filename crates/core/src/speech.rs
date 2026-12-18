//! Speech capability — see /agent-docs/capabilities/speech/CONTRACT.md.
//! On-device only — audio never leaves the machine. macOS 26+ uses
//! SpeechAnalyzer through the Swift bridge in swift/ChainSpeech.swift
//! (built by build.rs); older macOS falls back to `SFSpeechRecognizer`
//! with `requiresOnDeviceRecognition`, through objc2. Files AVFoundation
//! can't open (WebM, Opus) reach either one as samples decoded by
//! crate::sound. Every other platform is `Unsupported` for now.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

#[cfg(target_os = "macos")]
use crate::sound::Sound;

#[derive(Debug)]
pub enum SpeechError {
    /// No on-device model for the locale, or no recognizer on this platform.
    Unsupported(String),
    /// Another transcription is already running.
    Unavailable(String),
    /// The file has no sound track.
    NotFound(String),
    PermissionDenied(String),
    /// A bad option, e.g. a time range that ends before it starts.
    InvalidArgument(String),
    Cancelled,
    Other(String),
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

/// One recognized word with its time, in milliseconds from the start of the file.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WordTiming {
    pub text: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

/// Which recognizer produced a transcript.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EngineUsed {
    System,
    Model {
        #[serde(rename = "modelId")]
        model_id: String,
    },
}

#[derive(Debug, Serialize)]
pub struct Transcript {
    pub text: String,
    pub segments: Vec<Segment>,
    /// Only when `Options::words` asked for them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub words: Option<Vec<WordTiming>>,
    pub locale: String,
    pub engine: EngineUsed,
    /// Only when `Options::vocabulary` gave words: whether the recognizer favoured them.
    #[serde(rename = "vocabularyApplied", skip_serializing_if = "Option::is_none")]
    pub vocabulary_applied: Option<bool>,
}

/// A part of the file, in milliseconds from its start.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimeRange {
    pub from_ms: u64,
    pub to_ms: u64,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct Options<'a> {
    pub locale: Option<&'a str>,
    pub words: bool,
    pub range: Option<TimeRange>,
    /// Words and phrases the recognizer should favour.
    pub vocabulary: &'a [String],
}

pub const MAX_VOCABULARY_PHRASES: usize = 100;
pub const MAX_VOCABULARY_PHRASE_CHARS: usize = 100;

impl Options<'_> {
    fn checked_range(&self) -> Result<Option<TimeRange>, SpeechError> {
        match self.range {
            Some(range) if range.from_ms >= range.to_ms => {
                Err(SpeechError::InvalidArgument("the time range must end after it starts".to_string()))
            }
            range => Ok(range),
        }
    }

    fn checked_vocabulary(&self) -> Result<&[String], SpeechError> {
        if self.vocabulary.len() > MAX_VOCABULARY_PHRASES {
            return Err(SpeechError::InvalidArgument(format!("the vocabulary takes at most {MAX_VOCABULARY_PHRASES} phrases")));
        }
        for phrase in self.vocabulary {
            if phrase.trim().is_empty() {
                return Err(SpeechError::InvalidArgument("a vocabulary phrase is empty".to_string()));
            }
            if phrase.chars().count() > MAX_VOCABULARY_PHRASE_CHARS {
                return Err(SpeechError::InvalidArgument(format!(
                    "a vocabulary phrase is longer than {MAX_VOCABULARY_PHRASE_CHARS} characters"
                )));
            }
        }
        Ok(self.vocabulary)
    }
}

/// Moves every time in `transcript` later by `by_ms`: a range's times count
/// from the start of the file, not from the start of the range.
fn shift_times(transcript: &mut Transcript, by_ms: u64) {
    for segment in &mut transcript.segments {
        segment.start_ms += by_ms;
        segment.end_ms += by_ms;
    }
    for word in transcript.words.iter_mut().flatten() {
        word.start_ms += by_ms;
        word.end_ms += by_ms;
    }
}

fn word_timings(words: &[Word]) -> Vec<WordTiming> {
    words
        .iter()
        .map(|w| WordTiming {
            text: w.text.clone(),
            start_ms: (w.start * 1000.0).round() as u64,
            end_ms: (w.end * 1000.0).round() as u64,
        })
        .collect()
}

/// One recognized word (or punctuation-carrying token) with its timing, in seconds.
#[derive(Debug, Clone, Deserialize)]
struct Word {
    text: String,
    start: f64,
    end: f64,
}

/// A pause at least this long starts a new segment.
const SEGMENT_PAUSE_SECONDS: f64 = 0.8;
/// A sentence end starts a new segment once the current one is this long.
const SEGMENT_MIN_SENTENCE_SECONDS: f64 = 3.0;
/// No segment runs longer than this, sentence end or not.
const SEGMENT_MAX_SECONDS: f64 = 15.0;

/// Groups words into phrase-sized segments: split at a pause, at a
/// sentence end once the segment has some length, or at a length cap.
fn group_words(words: &[Word]) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut current: Vec<&Word> = Vec::new();
    for word in words {
        if let (Some(first), Some(last)) = (current.first(), current.last()) {
            let length = last.end - first.start;
            let ends_sentence = last.text.ends_with(['.', '?', '!']);
            if word.start - last.end >= SEGMENT_PAUSE_SECONDS
                || (ends_sentence && length >= SEGMENT_MIN_SENTENCE_SECONDS)
                || word.end - first.start > SEGMENT_MAX_SECONDS
            {
                segments.push(segment_of(&current));
                current.clear();
            }
        }
        current.push(word);
    }
    if !current.is_empty() {
        segments.push(segment_of(&current));
    }
    segments
}

fn segment_of(words: &[&Word]) -> Segment {
    Segment {
        start_ms: (words[0].start * 1000.0).round() as u64,
        end_ms: (words[words.len() - 1].end * 1000.0).round() as u64,
        text: words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "),
    }
}

/// `en_US` (NSLocale) → `en-US` (BCP-47), and back.
fn to_bcp47(identifier: &str) -> String {
    identifier.replace('_', "-")
}

fn to_locale_identifier(tag: &str) -> String {
    tag.replace('-', "_")
}

/// One transcription at a time per app (see CONTRACT.md).
static RUNNING: AtomicBool = AtomicBool::new(false);
/// Set by `cancel()`; the running transcription checks it when its task ends.
static CANCEL_REQUESTED: AtomicBool = AtomicBool::new(false);

struct RunningGuard;

impl RunningGuard {
    fn acquire() -> Result<Self, SpeechError> {
        if RUNNING.swap(true, Ordering::SeqCst) {
            return Err(SpeechError::Unavailable("a transcription is already running".to_string()));
        }
        CANCEL_REQUESTED.store(false, Ordering::SeqCst);
        Ok(Self)
    }
}

impl Drop for RunningGuard {
    fn drop(&mut self) {
        RUNNING.store(false, Ordering::SeqCst);
    }
}

/// SpeechAnalyzer (macOS 26+) through swift/ChainSpeech.swift's C functions.
#[cfg(target_os = "macos")]
mod analyzer {
    use std::ffi::{c_char, c_void, CStr, CString};
    use std::sync::mpsc;

    use super::*;

    // Finish status codes — keep in sync with ChainSpeech.swift.
    const STATUS_OK: i32 = 0;
    const STATUS_UNSUPPORTED: i32 = 1;
    const STATUS_CANCELLED: i32 = 2;

    type Progress = extern "C" fn(*mut c_void, f64);
    type Finish = extern "C" fn(*mut c_void, i32, *const c_char);
    type Read = extern "C" fn(*mut c_void, *mut f32, isize) -> isize;

    extern "C" {
        fn chain_speech_analyzer_available() -> bool;
        fn chain_speech_analyzer_cancel();
        fn chain_speech_analyzer_locales(context: *mut c_void, on_finish: Finish);
        fn chain_speech_analyzer_transcribe(
            path: *const c_char,
            locale: *const c_char,
            vocabulary: *const c_char,
            context: *mut c_void,
            on_progress: Progress,
            on_finish: Finish,
        );
        fn chain_speech_analyzer_transcribe_samples(
            sample_rate: f64,
            locale: *const c_char,
            vocabulary: *const c_char,
            reader: *mut c_void,
            read: Read,
            context: *mut c_void,
            on_progress: Progress,
            on_finish: Finish,
        );
    }

    enum Event {
        Progress(f64),
        Finished(i32, String),
    }

    /// `context` is a leaked `Sender<Event>`; Swift never calls back after `on_finish`.
    extern "C" fn forward_progress(context: *mut c_void, fraction: f64) {
        let sender = unsafe { &*(context as *const mpsc::Sender<Event>) };
        let _ = sender.send(Event::Progress(fraction));
    }

    extern "C" fn forward_finish(context: *mut c_void, status: i32, payload: *const c_char) {
        let sender = unsafe { &*(context as *const mpsc::Sender<Event>) };
        let payload = unsafe { CStr::from_ptr(payload) }.to_string_lossy().into_owned();
        let _ = sender.send(Event::Finished(status, payload));
    }

    /// Runs one bridge call and waits for its finish callback, forwarding progress.
    fn call(start: impl FnOnce(*mut c_void), mut progress: impl FnMut(f64)) -> (i32, String) {
        let (tx, rx) = mpsc::channel();
        let context = Box::into_raw(Box::new(tx));
        start(context.cast());
        let finished = loop {
            match rx.recv() {
                Ok(Event::Progress(fraction)) => progress(fraction),
                Ok(Event::Finished(status, payload)) => break (status, payload),
                Err(_) => unreachable!("the context keeps a sender alive"),
            }
        };
        drop(unsafe { Box::from_raw(context) });
        finished
    }

    fn to_error(status: i32, message: String) -> SpeechError {
        match status {
            STATUS_UNSUPPORTED => SpeechError::Unsupported(message),
            STATUS_CANCELLED => SpeechError::Cancelled,
            _ => SpeechError::Other(message),
        }
    }

    pub fn available() -> bool {
        unsafe { chain_speech_analyzer_available() }
    }

    pub fn cancel() {
        unsafe { chain_speech_analyzer_cancel() }
    }

    /// A cancel() that landed before Swift registered its task.
    fn cancel_if_requested() {
        if CANCEL_REQUESTED.load(Ordering::SeqCst) {
            cancel();
        }
    }

    pub fn locales() -> Result<Vec<String>, SpeechError> {
        let (status, payload) = call(|context| unsafe { chain_speech_analyzer_locales(context, forward_finish) }, |_| {});
        if status != STATUS_OK {
            return Err(to_error(status, payload));
        }
        serde_json::from_str(&payload).map_err(|e| SpeechError::Other(e.to_string()))
    }

    #[derive(Deserialize)]
    struct Recognized {
        words: Vec<Word>,
        text: String,
        locale: String,
        #[serde(rename = "vocabularyApplied")]
        vocabulary_applied: bool,
    }

    /// What Swift pulls samples from: the decoded sound, plus the call's
    /// event channel (`call`'s context) for reporting progress as it reads.
    struct Reader {
        sound: Sound,
        pending: Vec<f32>,
        events: *mut c_void,
        reported: f64,
        error: Option<SpeechError>,
    }

    extern "C" fn read_samples(reader: *mut c_void, out: *mut f32, capacity: isize) -> isize {
        let reader = unsafe { &mut *(reader as *mut Reader) };
        let out = unsafe { std::slice::from_raw_parts_mut(out, capacity.max(0) as usize) };
        while reader.pending.len() < out.len() && !CANCEL_REQUESTED.load(Ordering::SeqCst) {
            match reader.sound.next() {
                Ok(Some(chunk)) => reader.pending.extend(chunk),
                Ok(None) => break,
                Err(e) => {
                    reader.error = Some(e);
                    return -1;
                }
            }
        }
        let count = reader.pending.len().min(out.len());
        out[..count].copy_from_slice(&reader.pending[..count]);
        reader.pending.drain(..count);
        // Whole percents only, like the engine path.
        let fraction = (reader.sound.progress() * 100.0).floor() / 100.0;
        if fraction > reader.reported {
            reader.reported = fraction;
            forward_progress(reader.events, fraction.min(0.99));
        }
        count as isize
    }

    pub fn transcribe(
        input: Input,
        locale: Option<&str>,
        vocabulary: &[String],
        on_progress: impl FnMut(f64),
    ) -> Result<Transcript, SpeechError> {
        let locale = locale.map(CString::new).transpose().map_err(|e| SpeechError::Other(e.to_string()))?;
        let locale = locale.as_ref().map_or(std::ptr::null(), |l| l.as_ptr());
        // A JSON array of strings; JSON escapes any NUL, so this can't fail.
        let vocabulary_json = CString::new(serde_json::to_string(vocabulary).unwrap_or_default()).unwrap_or_default();
        let vocabulary_json = vocabulary_json.as_ptr();
        let mut reader = None;
        let (status, payload) = match input {
            Input::File(audio) => {
                let path = CString::new(audio.to_string_lossy().as_bytes()).map_err(|e| SpeechError::Other(e.to_string()))?;
                call(
                    |context| unsafe {
                        chain_speech_analyzer_transcribe(path.as_ptr(), locale, vocabulary_json, context, forward_progress, forward_finish);
                        cancel_if_requested();
                    },
                    on_progress,
                )
            }
            Input::Decoded(sound) => {
                let rate = f64::from(sound.sample_rate);
                let reader = reader.insert(Box::new(Reader {
                    sound,
                    pending: Vec::new(),
                    events: std::ptr::null_mut(),
                    reported: 0.0,
                    error: None,
                }));
                call(
                    |context| unsafe {
                        reader.events = context;
                        let reader: *mut Reader = &mut **reader;
                        chain_speech_analyzer_transcribe_samples(
                            rate,
                            locale,
                            vocabulary_json,
                            reader.cast(),
                            read_samples,
                            context,
                            forward_progress,
                            forward_finish,
                        );
                        cancel_if_requested();
                    },
                    on_progress,
                )
            }
        };
        if CANCEL_REQUESTED.load(Ordering::SeqCst) {
            return Err(SpeechError::Cancelled);
        }
        if let Some(error) = reader.and_then(|r| r.error) {
            return Err(error);
        }
        if status != STATUS_OK {
            return Err(to_error(status, payload));
        }
        let recognized: Recognized = serde_json::from_str(&payload).map_err(|e| SpeechError::Other(e.to_string()))?;
        Ok(Transcript {
            text: recognized.text,
            segments: group_words(&recognized.words),
            words: Some(word_timings(&recognized.words)),
            locale: recognized.locale,
            engine: EngineUsed::System,
            vocabulary_applied: (!vocabulary.is_empty()).then_some(recognized.vocabulary_applied),
        })
    }

}

/// `SFSpeechRecognizer` for macOS before 26. Needs Siri & Dictation on
/// and the app's speech-recognition authorization, unlike SpeechAnalyzer.
#[cfg(target_os = "macos")]
mod legacy {
    use std::sync::mpsc;
    use std::sync::Mutex;

    use block2::RcBlock;
    use objc2::rc::{autoreleasepool, Retained};
    use objc2::{AllocAnyThread, Message};
    use objc2_avf_audio::{AVAudioFile, AVAudioFormat, AVAudioPCMBuffer};
    use objc2_foundation::{NSArray, NSError, NSLocale, NSOperationQueue, NSString, NSURL};
    use objc2_speech::{
        SFSpeechAudioBufferRecognitionRequest, SFSpeechRecognitionRequest, SFSpeechRecognitionResult,
        SFSpeechRecognitionTask, SFSpeechRecognizer, SFSpeechRecognizerAuthorizationStatus,
        SFSpeechURLRecognitionRequest,
    };

    use super::*;

    /// The running task, so `cancel()` can reach it from another thread.
    struct RunningTask(Retained<SFSpeechRecognitionTask>);
    // SFSpeechRecognitionTask is documented thread-safe for cancel().
    unsafe impl Send for RunningTask {}
    static TASK: Mutex<Option<RunningTask>> = Mutex::new(None);

    enum Event {
        Progress(Vec<Word>),
        Finished(Vec<Word>, String),
        Failed(String),
    }

    fn authorize() -> Result<(), SpeechError> {
        let status = unsafe { SFSpeechRecognizer::authorizationStatus() };
        let status = if status == SFSpeechRecognizerAuthorizationStatus::NotDetermined {
            let (tx, rx) = mpsc::channel();
            let handler = RcBlock::new(move |status: SFSpeechRecognizerAuthorizationStatus| {
                let _ = tx.send(status);
            });
            unsafe { SFSpeechRecognizer::requestAuthorization(&handler) };
            rx.recv().map_err(|_| SpeechError::Other("speech authorization never answered".to_string()))?
        } else {
            status
        };
        match status {
            SFSpeechRecognizerAuthorizationStatus::Authorized => Ok(()),
            SFSpeechRecognizerAuthorizationStatus::Restricted => Err(SpeechError::PermissionDenied(
                "speech recognition is restricted on this Mac".to_string(),
            )),
            _ => Err(SpeechError::PermissionDenied(
                "speech recognition is turned off for this app in System Settings → Privacy & Security → Speech Recognition"
                    .to_string(),
            )),
        }
    }

    fn recognizer_for(tag: Option<&str>) -> Result<Retained<SFSpeechRecognizer>, SpeechError> {
        let recognizer = match tag {
            Some(tag) => {
                let locale = NSLocale::initWithLocaleIdentifier(
                    NSLocale::alloc(),
                    &NSString::from_str(&to_locale_identifier(tag)),
                );
                unsafe { SFSpeechRecognizer::initWithLocale(SFSpeechRecognizer::alloc(), &locale) }
            }
            None => unsafe { SFSpeechRecognizer::init(SFSpeechRecognizer::alloc()) },
        };
        let name = tag.map(str::to_string).unwrap_or_else(|| to_bcp47(&NSLocale::currentLocale().localeIdentifier().to_string()));
        let recognizer =
            recognizer.ok_or_else(|| SpeechError::Unsupported(format!("speech recognition doesn't support {name}")))?;
        if !unsafe { recognizer.supportsOnDeviceRecognition() } {
            return Err(SpeechError::Unsupported(format!(
                "no on-device speech model for {name} — download it by adding the language in System Settings → Keyboard → Dictation"
            )));
        }
        Ok(recognizer)
    }

    fn words_of(result: &SFSpeechRecognitionResult) -> (Vec<Word>, String) {
        let transcription = unsafe { result.bestTranscription() };
        let words = unsafe { transcription.segments() }
            .iter()
            .map(|segment| unsafe {
                let start = segment.timestamp();
                Word { text: segment.substring().to_string(), start, end: start + segment.duration() }
            })
            .collect();
        (words, unsafe { transcription.formattedString() }.to_string())
    }

    pub fn locales() -> Result<Vec<String>, SpeechError> {
        autoreleasepool(|_| {
            let mut tags: Vec<String> = unsafe { SFSpeechRecognizer::supportedLocales() }
                .iter()
                .filter(|locale| {
                    unsafe { SFSpeechRecognizer::initWithLocale(SFSpeechRecognizer::alloc(), locale) }
                        .is_some_and(|r| unsafe { r.supportsOnDeviceRecognition() })
                })
                .map(|locale| to_bcp47(&locale.localeIdentifier().to_string()))
                .collect();
            tags.sort();
            Ok(tags)
        })
    }

    pub fn cancel() {
        if let Some(task) = TASK.lock().expect("speech task mutex poisoned").as_ref() {
            unsafe { task.0.cancel() };
        }
    }

    /// The request and the audio's length in seconds.
    fn file_request(audio: &Path) -> Result<(Retained<SFSpeechRecognitionRequest>, f64), SpeechError> {
        let url = NSURL::fileURLWithPath(&NSString::from_str(&audio.to_string_lossy()));
        let file = unsafe { AVAudioFile::initForReading_error(AVAudioFile::alloc(), &url) }
            .map_err(|e| SpeechError::Other(format!("couldn't read the audio: {}", e.localizedDescription())))?;
        let duration = unsafe { file.length() as f64 / file.processingFormat().sampleRate() };
        let request = unsafe { SFSpeechURLRecognitionRequest::initWithURL(SFSpeechURLRecognitionRequest::alloc(), &url) };
        Ok((Retained::into_super(request), duration))
    }

    /// Appends the whole decoded sound up front, in one-second buffers; the
    /// recognizer queues what it hasn't read yet.
    fn decoded_request(mut sound: Sound) -> Result<(Retained<SFSpeechRecognitionRequest>, f64), SpeechError> {
        let rate = sound.sample_rate;
        let format = unsafe { AVAudioFormat::initStandardFormatWithSampleRate_channels(AVAudioFormat::alloc(), f64::from(rate), 1) }
            .ok_or_else(|| SpeechError::Other(format!("can't recognize audio at {rate} Hz")))?;
        let request = unsafe { SFSpeechAudioBufferRecognitionRequest::init(SFSpeechAudioBufferRecognitionRequest::alloc()) };
        let append = |samples: &[f32]| -> Result<(), SpeechError> {
            let buffer = unsafe { AVAudioPCMBuffer::initWithPCMFormat_frameCapacity(AVAudioPCMBuffer::alloc(), &format, samples.len() as u32) }
                .ok_or_else(|| SpeechError::Other("couldn't allocate an audio buffer".to_string()))?;
            unsafe {
                std::ptr::copy_nonoverlapping(samples.as_ptr(), (*buffer.floatChannelData()).as_ptr(), samples.len());
                buffer.setFrameLength(samples.len() as u32);
                request.appendAudioPCMBuffer(&buffer);
            }
            Ok(())
        };
        let mut pending = Vec::new();
        let mut frames = 0;
        while let Some(chunk) = sound.next()? {
            frames += chunk.len();
            pending.extend(chunk);
            if pending.len() >= rate as usize {
                append(&pending)?;
                pending.clear();
            }
        }
        if !pending.is_empty() {
            append(&pending)?;
        }
        unsafe { request.endAudio() };
        Ok((Retained::into_super(request), frames as f64 / f64::from(rate)))
    }

    pub fn transcribe(
        input: Input,
        locale: Option<&str>,
        vocabulary: &[String],
        mut on_progress: impl FnMut(f64),
    ) -> Result<Transcript, SpeechError> {
        authorize()?;
        autoreleasepool(|_| {
            let recognizer = recognizer_for(locale)?;
            let tag = to_bcp47(&unsafe { recognizer.locale() }.localeIdentifier().to_string());
            // Results arrive on this queue, never the main thread (which the
            // app's event loop owns).
            unsafe { recognizer.setQueue(&NSOperationQueue::new()) };

            let (request, duration) = match input {
                Input::File(audio) => file_request(audio)?,
                Input::Decoded(sound) => decoded_request(sound)?,
            };
            unsafe {
                request.setRequiresOnDeviceRecognition(true);
                request.setAddsPunctuation(true);
                request.setShouldReportPartialResults(true);
                if !vocabulary.is_empty() {
                    let phrases: Vec<_> = vocabulary.iter().map(|phrase| NSString::from_str(phrase)).collect();
                    request.setContextualStrings(&NSArray::from_retained_slice(&phrases));
                }
            }

            let (tx, rx) = mpsc::channel();
            let handler = RcBlock::new(move |result: *mut SFSpeechRecognitionResult, error: *mut NSError| {
                if let Some(result) = unsafe { result.as_ref() } {
                    let (words, text) = words_of(result);
                    let event = if unsafe { result.isFinal() } { Event::Finished(words, text) } else { Event::Progress(words) };
                    let _ = tx.send(event);
                } else if let Some(error) = unsafe { error.as_ref() } {
                    let _ = tx.send(Event::Failed(error.localizedDescription().to_string()));
                }
            });
            let task = unsafe { recognizer.recognitionTaskWithRequest_resultHandler(&request, &handler) };
            *TASK.lock().expect("speech task mutex poisoned") = Some(RunningTask(task.retain()));
            // A cancel() that landed before the task existed.
            if CANCEL_REQUESTED.load(Ordering::SeqCst) {
                unsafe { task.cancel() };
            }

            let outcome = loop {
                match rx.recv() {
                    Ok(Event::Progress(words)) => {
                        if let (Some(last), true) = (words.last(), duration > 0.0) {
                            on_progress((last.end / duration).min(0.99));
                        }
                    }
                    Ok(Event::Finished(words, text)) => break Ok((words, text)),
                    Ok(Event::Failed(message)) => break Err(message),
                    Err(_) => break Err("speech recognition ended without a result".to_string()),
                }
            };
            *TASK.lock().expect("speech task mutex poisoned") = None;

            if CANCEL_REQUESTED.load(Ordering::SeqCst) {
                return Err(SpeechError::Cancelled);
            }
            match outcome {
                Ok((words, text)) => {
                    on_progress(1.0);
                    Ok(Transcript {
                        text,
                        segments: group_words(&words),
                        words: Some(word_timings(&words)),
                        locale: tag,
                        engine: EngineUsed::System,
                        vocabulary_applied: (!vocabulary.is_empty()).then_some(true),
                    })
                }
                // Audio with no speech ends in an error, not an empty result.
                Err(message) if message.contains("No speech detected") => {
                    on_progress(1.0);
                    Ok(Transcript {
                        text: String::new(),
                        segments: Vec::new(),
                        words: Some(Vec::new()),
                        locale: tag,
                        engine: EngineUsed::System,
                        vocabulary_applied: (!vocabulary.is_empty()).then_some(true),
                    })
                }
                Err(message) if message.contains("Dictation are disabled") => Err(SpeechError::PermissionDenied(
                    "on-device speech recognition needs Dictation — turn it on in System Settings → Keyboard → Dictation"
                        .to_string(),
                )),
                Err(message) => Err(SpeechError::Other(message)),
            }
        })
    }
}

/// What the OS engine reads: a file AVFoundation opens itself, or sound
/// decoded by crate::sound when it can't (WebM, Opus) — or when the file
/// has no sound track, which `Sound::open` rejects as `NotFound`.
#[cfg(target_os = "macos")]
enum Input<'a> {
    File(&'a Path),
    Decoded(Sound),
}

#[cfg(target_os = "macos")]
impl<'a> Input<'a> {
    fn of(audio: &'a Path, range: Option<TimeRange>) -> Result<Self, SpeechError> {
        use objc2::AllocAnyThread;
        use objc2_avf_audio::AVAudioFile;
        use objc2_foundation::{NSString, NSURL};

        if let Some(range) = range {
            let mut sound = Sound::open(audio)?;
            sound.window(range.from_ms, range.to_ms);
            return Ok(Input::Decoded(sound));
        }
        let readable = objc2::rc::autoreleasepool(|_| {
            let url = NSURL::fileURLWithPath(&NSString::from_str(&audio.to_string_lossy()));
            unsafe { AVAudioFile::initForReading_error(AVAudioFile::alloc(), &url) }.is_ok_and(|file| unsafe { file.length() } > 0)
        });
        Ok(if readable { Input::File(audio) } else { Input::Decoded(Sound::open(audio)?) })
    }
}

#[cfg(target_os = "macos")]
pub fn transcribe(audio: &Path, options: &Options, on_progress: impl FnMut(f64)) -> Result<Transcript, SpeechError> {
    let range = options.checked_range()?;
    let vocabulary = options.checked_vocabulary()?;
    let _running = RunningGuard::acquire()?;
    let input = Input::of(audio, range)?;
    let mut transcript = if analyzer::available() {
        analyzer::transcribe(input, options.locale, vocabulary, on_progress)?
    } else {
        legacy::transcribe(input, options.locale, vocabulary, on_progress)?
    };
    if let Some(range) = range {
        shift_times(&mut transcript, range.from_ms);
    }
    if !options.words {
        transcript.words = None;
    }
    Ok(transcript)
}

#[cfg(target_os = "macos")]
pub fn cancel() {
    CANCEL_REQUESTED.store(true, Ordering::SeqCst);
    if analyzer::available() {
        analyzer::cancel();
    } else {
        legacy::cancel();
    }
}

#[cfg(target_os = "macos")]
pub fn locales() -> Result<Vec<String>, SpeechError> {
    if analyzer::available() {
        analyzer::locales()
    } else {
        legacy::locales()
    }
}

#[cfg(not(target_os = "macos"))]
pub fn transcribe(_audio: &Path, options: &Options, _on_progress: impl FnMut(f64)) -> Result<Transcript, SpeechError> {
    options.checked_range()?;
    options.checked_vocabulary()?;
    let _running = RunningGuard::acquire()?;
    Err(SpeechError::Unsupported(
        "this platform has no built-in speech engine — install a speech model and pass it as `engine`".to_string(),
    ))
}

#[cfg(not(target_os = "macos"))]
pub fn cancel() {
    CANCEL_REQUESTED.store(true, Ordering::SeqCst);
}

/// Transcribes with an installed sherpa-onnx model instead of the OS
/// engine — every platform. Shares the one-at-a-time rule and `cancel()`.
pub fn transcribe_with_engine(
    audio: &Path,
    engine: &crate::sherpa::Engine,
    options: &Options,
    on_progress: impl FnMut(f64),
) -> Result<Transcript, SpeechError> {
    let range = options.checked_range()?;
    let vocabulary = options.checked_vocabulary()?;
    if options.words {
        return Err(SpeechError::Unsupported("installed speech models don't report word times yet".to_string()));
    }
    let _running = RunningGuard::acquire()?;
    let mut transcript =
        crate::sherpa::transcribe(audio, engine, options.locale, range, &|| CANCEL_REQUESTED.load(Ordering::SeqCst), on_progress)?;
    if let Some(range) = range {
        shift_times(&mut transcript, range.from_ms);
    }
    transcript.engine = EngineUsed::Model { model_id: engine.model_id.clone() };
    // Installed models can't be biased yet.
    transcript.vocabulary_applied = (!vocabulary.is_empty()).then_some(false);
    Ok(transcript)
}

#[cfg(not(target_os = "macos"))]
pub fn locales() -> Result<Vec<String>, SpeechError> {
    Err(SpeechError::Unsupported("speech recognition isn't available on this platform yet".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, start: f64, end: f64) -> Word {
        Word { text: text.to_string(), start, end }
    }

    #[test]
    fn groups_words_at_pauses_and_sentence_ends() {
        let words = vec![
            word("Photosynthesis", 0.0, 0.8),
            word("makes", 0.9, 1.2),
            word("sugar.", 1.3, 3.2),
            word("Next", 3.3, 3.6),
            word("topic", 3.7, 4.0),
            word("after", 5.5, 5.8),
            word("pause", 5.9, 6.2),
        ];
        let segments = group_words(&words);
        let texts: Vec<_> = segments.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, vec!["Photosynthesis makes sugar.", "Next topic", "after pause"]);
        assert_eq!((segments[0].start_ms, segments[0].end_ms), (0, 3200));
        assert_eq!((segments[2].start_ms, segments[2].end_ms), (5500, 6200));
    }

    #[test]
    fn short_sentences_stay_together_and_long_runs_are_capped() {
        let short = vec![word("Yes.", 0.0, 0.4), word("Right.", 0.5, 0.9)];
        assert_eq!(group_words(&short).len(), 1);

        let long: Vec<Word> = (0..40).map(|i| word("word", i as f64 * 0.5, i as f64 * 0.5 + 0.4)).collect();
        let segments = group_words(&long);
        assert!(segments.len() >= 2);
        assert!(segments.iter().all(|s| s.end_ms - s.start_ms <= 15_000));
        assert!(group_words(&[]).is_empty());
    }

    #[test]
    fn a_range_must_end_after_it_starts() {
        let options = |from_ms, to_ms| Options { range: Some(TimeRange { from_ms, to_ms }), ..Options::default() };
        assert!(options(1000, 2000).checked_range().unwrap().is_some());
        assert!(matches!(options(2000, 2000).checked_range(), Err(SpeechError::InvalidArgument(_))));
        assert!(matches!(options(3000, 2000).checked_range(), Err(SpeechError::InvalidArgument(_))));
        assert!(Options::default().checked_range().unwrap().is_none());
    }

    #[test]
    fn a_vocabulary_is_bounded_and_has_no_empty_phrases() {
        let check = |phrases: &[String]| Options { vocabulary: phrases, ..Options::default() }.checked_vocabulary().map(<[String]>::len);
        assert_eq!(check(&[]).unwrap(), 0);
        assert_eq!(check(&["Claude".to_string(), "lazify-chain".to_string()]).unwrap(), 2);
        assert_eq!(check(&vec!["a".to_string(); MAX_VOCABULARY_PHRASES]).unwrap(), MAX_VOCABULARY_PHRASES);
        assert!(matches!(check(&vec!["a".to_string(); MAX_VOCABULARY_PHRASES + 1]), Err(SpeechError::InvalidArgument(_))));
        assert!(matches!(check(&["  ".to_string()]), Err(SpeechError::InvalidArgument(_))));
        assert!(matches!(check(&["é".repeat(MAX_VOCABULARY_PHRASE_CHARS + 1)]), Err(SpeechError::InvalidArgument(_))));
        assert_eq!(check(&["é".repeat(MAX_VOCABULARY_PHRASE_CHARS)]).unwrap(), 1);
    }

    #[test]
    fn shifting_moves_segments_and_words_from_the_start_of_the_file() {
        let words = vec![word("hello", 0.5, 0.9), word("there", 1.0, 1.4)];
        let mut transcript = Transcript {
            text: "hello there".to_string(),
            segments: group_words(&words),
            words: Some(word_timings(&words)),
            locale: "en-US".to_string(),
            engine: EngineUsed::System,
            vocabulary_applied: None,
        };
        shift_times(&mut transcript, 60_000);
        assert_eq!((transcript.segments[0].start_ms, transcript.segments[0].end_ms), (60_500, 61_400));
        let timed = transcript.words.unwrap();
        assert_eq!((timed[1].start_ms, timed[1].end_ms), (61_000, 61_400));
    }

    #[test]
    fn a_transcript_reports_its_engine_and_leaves_out_words_nobody_asked_for() {
        let transcript = |engine, words| Transcript {
            text: String::new(),
            segments: Vec::new(),
            words,
            locale: "en-US".to_string(),
            engine,
            vocabulary_applied: None,
        };
        let system = serde_json::to_value(transcript(EngineUsed::System, None)).unwrap();
        assert_eq!(system["engine"], serde_json::json!({ "kind": "system" }));
        assert!(system.get("words").is_none());
        assert!(system.get("vocabularyApplied").is_none());
        let ignored = Transcript { vocabulary_applied: Some(false), ..transcript(EngineUsed::System, None) };
        assert_eq!(serde_json::to_value(ignored).unwrap()["vocabularyApplied"], false);
        let model = serde_json::to_value(transcript(
            EngineUsed::Model { model_id: "whisper-base".to_string() },
            Some(vec![WordTiming { text: "a".to_string(), start_ms: 1, end_ms: 2 }]),
        ))
        .unwrap();
        assert_eq!(model["engine"], serde_json::json!({ "kind": "model", "modelId": "whisper-base" }));
        assert_eq!(model["words"][0], serde_json::json!({ "text": "a", "startMs": 1, "endMs": 2 }));
    }

    #[test]
    fn converts_locale_identifiers() {
        assert_eq!(to_bcp47("en_US"), "en-US");
        assert_eq!(to_locale_identifier("zh-Hans-CN"), "zh_Hans_CN");
    }

    /// Every speaking fixture says this one sentence.
    const SENTENCE: &str = "photosynthesis turns light into sugar inside the leaf";
    const SPOKEN: [&str; 8] =
        ["lecture.mp4", "lecture.mov", "lecture.m4v", "lecture.webm", "lecture.mkv", "recorded.webm", "note.opus", "note.ogg"];

    fn fixture(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/speech").join(name)
    }

    /// Transcribes every fixture, checking the sentence, timestamps and progress.
    fn transcribes_every_container(engine: &str, transcribe: impl Fn(&Path, &mut dyn FnMut(f64)) -> Result<Transcript, SpeechError>) {
        for name in SPOKEN {
            let mut fractions = Vec::new();
            let transcript = transcribe(&fixture(name), &mut |f| fractions.push(f)).unwrap_or_else(|e| panic!("{engine} {name}: {e:?}"));
            let heard: String = transcript.text.to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == ' ').collect();
            for word in SENTENCE.split(' ') {
                assert!(heard.contains(word), "{engine} {name}: \"{}\" lacks \"{word}\"", transcript.text);
            }
            let (first, last) = (transcript.segments.first().unwrap(), transcript.segments.last().unwrap());
            assert!(first.start_ms < 1000 && (2500..3700).contains(&last.end_ms), "{engine} {name}: {:?}", transcript.segments);
            assert_eq!(fractions.last(), Some(&1.0), "{engine} {name}: progress {fractions:?}");
            assert!(fractions.windows(2).all(|w| w[0] <= w[1]), "{engine} {name}: progress {fractions:?}");
        }
    }

    /// The OS engine, only when CHAIN_TEST_SYSTEM_SPEECH is set (it may
    /// download the en-US model; macOS only). Run with `--test-threads=1`:
    /// the engine takes one transcription at a time.
    #[cfg(target_os = "macos")]
    #[test]
    fn system_engine_transcribes_video_and_opus() {
        if std::env::var_os("CHAIN_TEST_SYSTEM_SPEECH").is_none() {
            eprintln!("skipped: set CHAIN_TEST_SYSTEM_SPEECH to run against the OS engine");
            return;
        }
        let options = Options { locale: Some("en-US"), ..Options::default() };
        transcribes_every_container("system", |path, progress| transcribe(path, &options, progress));
        assert!(matches!(transcribe(&fixture("silent.mp4"), &options, |_| {}), Err(SpeechError::NotFound(_))));
    }

    /// Words and a time range on the OS engine, same switch as above. The
    /// fixture says the sentence in about the first 3.3 s; asking for
    /// 1.0-3.3 s must give times from the start of the file, not the range.
    #[cfg(target_os = "macos")]
    #[test]
    fn system_engine_gives_word_times_and_honours_a_range() {
        if std::env::var_os("CHAIN_TEST_SYSTEM_SPEECH").is_none() {
            eprintln!("skipped: set CHAIN_TEST_SYSTEM_SPEECH to run against the OS engine");
            return;
        }
        let whole = Options { locale: Some("en-US"), words: true, ..Options::default() };
        let all = transcribe(&fixture("lecture.mp4"), &whole, |_| {}).unwrap();
        assert_eq!(all.engine, EngineUsed::System);
        assert!(all.words.as_ref().is_some_and(|w| w.len() >= 6), "{:?}", all.words);

        let part = Options { range: Some(TimeRange { from_ms: 1000, to_ms: 3300 }), ..whole };
        let later = transcribe(&fixture("lecture.mp4"), &part, |_| {}).unwrap();
        let words = later.words.unwrap();
        assert!(!words.is_empty() && words.len() < all.words.unwrap().len());
        assert!(words.iter().all(|w| w.start_ms >= 900 && w.end_ms <= 3700), "{words:?}");
        assert!(later.segments[0].start_ms >= 900, "{:?}", later.segments);

        let without = Options { words: false, ..whole };
        assert!(transcribe(&fixture("lecture.mp4"), &without, |_| {}).unwrap().words.is_none());
    }

    /// `names.m4a` says "Open Mneme and ask Kwyjibo to sync the Zorblatt
    /// board with Anuboost, then tell Quixel Nyx it is done." Same switch
    /// as above. Without a vocabulary the OS engine hears none of the names.
    #[cfg(target_os = "macos")]
    #[test]
    fn system_engine_favours_a_vocabulary() {
        if std::env::var_os("CHAIN_TEST_SYSTEM_SPEECH").is_none() {
            eprintln!("skipped: set CHAIN_TEST_SYSTEM_SPEECH to run against the OS engine");
            return;
        }
        let names = ["Mneme", "Kwyjibo", "Zorblatt", "Anuboost", "Quixel Nyx"].map(String::from);
        let plain = Options { locale: Some("en-US"), words: true, ..Options::default() };
        let unbiased = transcribe(&fixture("names.m4a"), &plain, |_| {}).unwrap();
        assert_eq!(unbiased.vocabulary_applied, None);
        assert!(!unbiased.text.contains("Kwyjibo"), "{}", unbiased.text);

        // The whole file is read by the OS; a range goes through Chain's own decoding.
        let whole = Options { vocabulary: &names, ..plain };
        let ranged = Options { range: Some(TimeRange { from_ms: 0, to_ms: 60_000 }), ..whole };
        for options in [whole, ranged] {
            let biased = transcribe(&fixture("names.m4a"), &options, |_| {}).unwrap();
            assert_eq!(biased.vocabulary_applied, Some(true));
            let heard = names.iter().filter(|name| biased.text.contains(name.as_str())).count();
            assert!(heard >= 4, "only {heard} names in {:?}", biased.text);
            assert!(biased.words.is_some_and(|w| w.len() >= 15 && w.windows(2).all(|pair| pair[0].start_ms <= pair[1].start_ms)));
            assert!(!biased.segments.is_empty());
        }
    }

    /// Whisper base through sherpa-onnx, only when CHAIN_TEST_SPEECH_MODELS
    /// names a models folder holding whisper-base/ and silero-vad/ (as an
    /// app's desktop.models folder does).
    #[cfg(not(chain_no_sherpa))]
    #[test]
    fn model_engine_transcribes_video_and_opus() {
        let Some(dir) = std::env::var_os("CHAIN_TEST_SPEECH_MODELS").map(std::path::PathBuf::from) else {
            eprintln!("skipped: set CHAIN_TEST_SPEECH_MODELS to run against real models");
            return;
        };
        let whisper = |file: &str| dir.join("whisper-base").join(file).to_string_lossy().into_owned();
        let engine = crate::sherpa::Engine {
            asr: crate::sherpa::AsrModelConfig::Whisper {
                encoder: whisper("base-encoder.int8.onnx"),
                decoder: whisper("base-decoder.int8.onnx"),
                tokens: whisper("base-tokens.txt"),
                language: None,
            },
            vad_model: dir.join("silero-vad/silero_vad.onnx"),
            model_id: "whisper-base".to_string(),
        };
        let options = Options { locale: Some("en-US"), ..Options::default() };
        transcribes_every_container("whisper", |path, progress| transcribe_with_engine(path, &engine, &options, progress));
        assert!(matches!(
            transcribe_with_engine(&fixture("silent.mp4"), &engine, &Options::default(), |_| {}),
            Err(SpeechError::NotFound(_))
        ));
    }

    #[test]
    fn only_one_transcription_runs_at_a_time() {
        let first = RunningGuard::acquire().unwrap();
        assert!(matches!(RunningGuard::acquire(), Err(SpeechError::Unavailable(_))));
        drop(first);
        drop(RunningGuard::acquire().unwrap());
    }
}
