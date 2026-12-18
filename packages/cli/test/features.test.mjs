// chain build compiles in only the optional capabilities an app calls
// (lazify request 29). Runs on the built output: `npm run build && npm test`.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';

import {
	capabilityFeatures,
	leftOutCapabilities,
	panicStrategy,
	selectCapabilities
} from '../dist/features.js';

function app(chain, sources = {}) {
	const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'chain-features-'));
	fs.writeFileSync(path.join(dir, 'package.json'), JSON.stringify({ name: 'app', chain }));
	for (const [file, text] of Object.entries(sources)) {
		fs.mkdirSync(path.dirname(path.join(dir, file)), { recursive: true });
		fs.writeFileSync(path.join(dir, file), text);
	}
	return dir;
}

test('detects desktop.<name> calls in src/, and nothing else', () => {
	const dir = app(undefined, {
		'src/record.tsx': 'await desktop.audioRecorder.start(); desktop?.share.show([]);',
		'src/deep/ocr.ts': 'const text = await desktop\n  .vision.recognizeText(image);',
		'src/notes.md': 'desktop.speech',
		'src/node_modules/x/index.js': 'desktop.embeddings',
		'lib/other.ts': 'desktop.tts'
	});
	const selection = selectCapabilities(dir);
	assert.deepEqual(selection, { included: ['audioRecorder', 'vision', 'share'], declared: false });
	assert.deepEqual(capabilityFeatures(selection), ['audio-recorder', 'vision', 'share']);
	assert.deepEqual(leftOutCapabilities(selection), ['speech', 'tts', 'embeddings', 'sqlServer']);
});

test('speechRecognizer is not desktop.speech', () => {
	assert.deepEqual(
		selectCapabilities(app(undefined, { 'src/a.ts': 'desktop.speechRecognizer()' })).included,
		[]
	);
});

test('package.json "chain.capabilities" replaces detection', () => {
	const dir = app({ capabilities: ['speech'] }, { 'src/a.ts': 'desktop.share.show([])' });
	assert.deepEqual(selectCapabilities(dir), { included: ['speech'], declared: true });
	assert.deepEqual(
		selectCapabilities(app({ capabilities: [] }, { 'src/a.ts': 'desktop.share' })).included,
		[]
	);
});

test('rejects an unknown name in "chain.capabilities"', () => {
	assert.throws(
		() => selectCapabilities(app({ capabilities: ['audio-recorder'] })),
		/must be a list of: speech, tts/
	);
	assert.throws(() => selectCapabilities(app({ capabilities: 'speech' })), /must be a list of/);
});

test('a release build unwinds only when SQL Server is compiled in, unless package.json says', () => {
	assert.equal(panicStrategy(app(undefined, { 'src/a.ts': 'desktop.share.show([])' })), 'abort');
	assert.equal(
		panicStrategy(app(undefined, { 'src/a.ts': 'desktop.sqlServer.connections' })),
		'unwind'
	);
	assert.equal(panicStrategy(app({ capabilities: ['sqlServer'] })), 'unwind');
	assert.equal(
		panicStrategy(app({ panic: 'abort' }, { 'src/a.ts': 'desktop.sqlServer' })),
		'abort'
	);
	assert.equal(panicStrategy(app({ panic: 'unwind' })), 'unwind');
	assert.throws(() => panicStrategy(app({ panic: 'ignore' })), /chain\.panic/);
});
