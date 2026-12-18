//! Clipboard capability — see /agent-docs/capabilities/clipboard/CONTRACT.md.
//! Reads NSPasteboard's general pasteboard on macOS: plain text, or the
//! image as PNG (a TIFF copy, which is what screenshots put there, is
//! converted).

#[derive(Debug)]
pub enum ClipboardError {
    Unsupported(String),
    Other(String),
}

#[cfg(target_os = "macos")]
mod native {
    use objc2::rc::Retained;
    use objc2_app_kit::{
        NSBitmapImageFileType, NSBitmapImageRep, NSPasteboard, NSPasteboardTypeFileURL, NSPasteboardTypePNG,
        NSPasteboardTypeString, NSPasteboardTypeTIFF,
    };
    use objc2_foundation::{NSData, NSDictionary};

    use super::ClipboardError;

    pub fn read_text(pasteboard: &NSPasteboard) -> Option<String> {
        let text = unsafe { pasteboard.stringForType(NSPasteboardTypeString) }?.to_string();
        (!text.is_empty()).then_some(text)
    }

    pub fn read_image(pasteboard: &NSPasteboard) -> Result<Option<Vec<u8>>, ClipboardError> {
        if unsafe { pasteboard.dataForType(NSPasteboardTypeFileURL) }.is_some() {
            return Ok(None);
        }
        if let Some(png) = unsafe { pasteboard.dataForType(NSPasteboardTypePNG) } {
            return Ok(Some(png.to_vec()));
        }
        let Some(tiff) = (unsafe { pasteboard.dataForType(NSPasteboardTypeTIFF) }) else {
            return Ok(None);
        };
        png_from_tiff(&tiff).map(Some)
    }

    fn png_from_tiff(tiff: &NSData) -> Result<Vec<u8>, ClipboardError> {
        let convert = || -> Option<Retained<NSData>> {
            let bitmap = NSBitmapImageRep::imageRepWithData(tiff)?;
            unsafe { bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }
        };
        convert()
            .map(|png| png.to_vec())
            .ok_or_else(|| ClipboardError::Other("couldn't convert the clipboard's image to PNG".to_string()))
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use objc2_foundation::NSString;

        fn private_pasteboard() -> Retained<NSPasteboard> {
            NSPasteboard::pasteboardWithUniqueName()
        }

        fn tiny_tiff() -> Retained<NSData> {
            let bitmap = unsafe {
                use objc2::AllocAnyThread;
                use objc2_app_kit::NSDeviceRGBColorSpace;
                NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                    NSBitmapImageRep::alloc(),
                    std::ptr::null_mut(),
                    2,
                    2,
                    8,
                    4,
                    true,
                    false,
                    NSDeviceRGBColorSpace,
                    0,
                    0,
                )
                .expect("a 2x2 bitmap")
            };
            unsafe { bitmap.representationUsingType_properties(NSBitmapImageFileType::TIFF, &NSDictionary::new()) }
                .expect("tiff data")
        }

        #[test]
        fn empty_pasteboard_reads_nothing() {
            let pasteboard = private_pasteboard();
            assert_eq!(read_text(&pasteboard), None);
            assert!(read_image(&pasteboard).unwrap().is_none());
        }

        #[test]
        fn text_round_trips_and_empty_text_is_none() {
            let pasteboard = private_pasteboard();
            unsafe {
                pasteboard.setString_forType(&NSString::from_str("héllo\nworld"), NSPasteboardTypeString);
            }
            assert_eq!(read_text(&pasteboard).as_deref(), Some("héllo\nworld"));
            unsafe {
                pasteboard.clearContents();
                pasteboard.setString_forType(&NSString::from_str(""), NSPasteboardTypeString);
            }
            assert_eq!(read_text(&pasteboard), None);
        }

        #[test]
        fn tiff_copy_comes_back_as_png() {
            let pasteboard = private_pasteboard();
            unsafe { pasteboard.setData_forType(Some(&tiny_tiff()), NSPasteboardTypeTIFF) };
            let png = read_image(&pasteboard).unwrap().expect("an image");
            assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        }

        #[test]
        fn png_copy_is_returned_as_is() {
            let pasteboard = private_pasteboard();
            let bytes = b"\x89PNG\r\n\x1a\nrest";
            unsafe { pasteboard.setData_forType(Some(&NSData::with_bytes(bytes)), NSPasteboardTypePNG) };
            assert_eq!(read_image(&pasteboard).unwrap().as_deref(), Some(&bytes[..]));
        }

        #[test]
        fn copied_file_is_not_an_image() {
            let pasteboard = private_pasteboard();
            unsafe {
                pasteboard.setString_forType(&NSString::from_str("file:///tmp/a.txt"), NSPasteboardTypeFileURL);
                pasteboard.setData_forType(Some(&tiny_tiff()), NSPasteboardTypeTIFF);
            }
            assert!(read_image(&pasteboard).unwrap().is_none());
        }
    }

    pub fn general() -> Retained<NSPasteboard> {
        NSPasteboard::generalPasteboard()
    }
}

pub fn read_text() -> Result<Option<String>, ClipboardError> {
    #[cfg(target_os = "macos")]
    {
        Ok(native::read_text(&native::general()))
    }
    #[cfg(not(target_os = "macos"))]
    Err(unsupported())
}

/// PNG bytes of the clipboard's image, or None.
pub fn read_image() -> Result<Option<Vec<u8>>, ClipboardError> {
    #[cfg(target_os = "macos")]
    {
        native::read_image(&native::general())
    }
    #[cfg(not(target_os = "macos"))]
    Err(unsupported())
}

#[cfg(not(target_os = "macos"))]
fn unsupported() -> ClipboardError {
    ClipboardError::Unsupported("reading the clipboard isn't implemented on this platform yet".to_string())
}
