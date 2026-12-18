import fs from 'node:fs';
import path from 'node:path';

export interface DocumentType {
	extension: string;
	name: string;
	/** Absolute path of the .icns file (macOS). */
	icon: string;
	/** Folders the OS shows as one file. */
	package: boolean;
}

/**
 * Document types the OS opens in the app, declared in its package.json:
 *
 *   "chain": { "documentTypes": [
 *     { "extension": "chronos", "name": "Chronos project", "icon": "asset/document.icns", "package": true }
 *   ] }
 *
 * macOS gets an Info.plist with the type exported and registered
 * (generated into the native project); the extensions are compiled in as
 * CHAIN_DOCUMENT_TYPES (see templates/documents.rs).
 * See agent-docs/capabilities/documents/CONTRACT.md.
 */
export function documentTypes(cwd: string): DocumentType[] {
	const pkg = JSON.parse(fs.readFileSync(path.join(cwd, 'package.json'), 'utf8')) as {
		chain?: { documentTypes?: unknown };
	};
	const declared = pkg.chain?.documentTypes ?? [];
	if (!Array.isArray(declared))
		throw new TypeError('package.json "chain.documentTypes" must be a list.');
	return declared.map((entry, index) => {
		const where = `package.json "chain.documentTypes[${index}]"`;
		const { extension, name, icon, package: isPackage } = (entry ?? {}) as Record<string, unknown>;
		if (typeof extension !== 'string' || !/^[a-z0-9]{1,16}$/.test(extension)) {
			throw new TypeError(
				`${where}.extension must be lowercase letters and digits, without the dot.`
			);
		}
		if (typeof name !== 'string' || name.trim() === '')
			throw new TypeError(`${where}.name is required.`);
		if (typeof icon !== 'string' || !icon.endsWith('.icns')) {
			throw new TypeError(`${where}.icon must be a .icns file, relative to the app folder.`);
		}
		const iconPath = path.resolve(cwd, icon);
		if (!fs.existsSync(iconPath)) throw new Error(`${where}.icon: ${icon} doesn't exist.`);
		if (isPackage !== undefined && typeof isPackage !== 'boolean') {
			throw new TypeError(`${where}.package must be true or false.`);
		}
		return { extension, name, icon: iconPath, package: isPackage === true };
	});
}

export function documentTypesOrExit(cwd: string): DocumentType[] {
	try {
		return documentTypes(cwd);
	} catch (error) {
		console.error(`Error: ${(error as Error).message}`);
		process.exit(1);
	}
}

const escapeXml = (text: string) =>
	text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');

/** Where the icon is inside the app's Resources folder. */
export const iconResource = (type: DocumentType) => `${type.extension}-document.icns`;

export function typeIdentifier(appIdentifier: string, type: DocumentType): string {
	return `${appIdentifier}.document.${type.extension}`;
}

/** The Info.plist keys that export each type, register the app as its editor and give it its icon. */
export function infoPlist(appIdentifier: string, types: DocumentType[]): string {
	const strings = (values: string[]) =>
		values.map((v) => `<string>${escapeXml(v)}</string>`).join('');
	const documentTypeEntries = types.map(
		(type) => `<dict>
  <key>CFBundleTypeName</key><string>${escapeXml(type.name)}</string>
  <key>CFBundleTypeRole</key><string>Editor</string>
  <key>CFBundleTypeIconFile</key><string>${iconResource(type)}</string>
  <key>LSHandlerRank</key><string>Owner</string>
  <key>LSItemContentTypes</key><array>${strings([typeIdentifier(appIdentifier, type)])}</array>${
		type.package ? '\n  <key>LSTypeIsPackage</key><true/>' : ''
	}
</dict>`
	);
	const exportedEntries = types.map(
		(type) => `<dict>
  <key>UTTypeIdentifier</key><string>${typeIdentifier(appIdentifier, type)}</string>
  <key>UTTypeDescription</key><string>${escapeXml(type.name)}</string>
  <key>UTTypeConformsTo</key><array>${strings(type.package ? ['com.apple.package', 'public.item'] : ['public.data'])}</array>
  <key>UTTypeIconFile</key><string>${iconResource(type)}</string>
  <key>UTTypeTagSpecification</key><dict>
    <key>public.filename-extension</key><array>${strings([type.extension])}</array>
  </dict>
</dict>`
	);
	return `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
<key>CFBundleDocumentTypes</key>
<array>
${documentTypeEntries.join('\n')}
</array>
<key>UTExportedTypeDeclarations</key>
<array>
${exportedEntries.join('\n')}
</array>
</dict>
</plist>
`;
}
