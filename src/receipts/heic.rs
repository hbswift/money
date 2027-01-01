//! HEIC photos on a Mac: one decoded by ImageIO, the system's own decoder, into a PNG held in
//! memory, which Rune then reads like any other. Upright, and no larger than asked.
//!
//! **This is the second of the crate's two modules with `unsafe`** (`books/touch_id.rs` is the
//! first; the owner agreed to one for drawing, January 2027): Rune draws HEIC only through
//! libheif, which a Mac doesn't have, and `objc2-image-io` marks every ImageIO call unsafe.
//! Nothing here touches the disk, starts another process or needs the main thread.
//! It compiles for the Mac and has never run on one.

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn png(bytes: &[u8], edge: u32) -> Option<Vec<u8>> {
    use objc2::rc::autoreleasepool;
    use objc2_core_foundation::{CFBoolean, CFData, CFDictionary, CFMutableData, CFNumber, CFString, CFType};
    use objc2_image_io::{
        CGImageDestination, CGImageSource, kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform, kCGImageSourceShouldCache,
        kCGImageSourceThumbnailMaxPixelSize,
    };
    autoreleasepool(|_| {
        let data = CFData::from_bytes(bytes);
        // SAFETY: these are constants of ImageIO's, set before the process starts.
        let [always, upright, most, cache] = unsafe {
            [kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform, kCGImageSourceThumbnailMaxPixelSize, kCGImageSourceShouldCache]
        };
        let edge = CFNumber::new_i64(i64::from(edge));
        let (yes, no): (&CFType, &CFType) = (CFBoolean::new(true), CFBoolean::new(false));
        let options = CFDictionary::<CFString, CFType>::from_slices(&[always, upright, most, cache], &[yes, yes, &edge, no]);
        // SAFETY: `data` holds a copy of the bytes and outlives the source. The options are a
        // dictionary of ImageIO's own keys to the booleans and the number it documents for
        // them. ImageIO answers null for what it can't read, which the binding makes `None`.
        let image = unsafe {
            let source = CGImageSource::with_data(&data, None)?;
            source.thumbnail_at_index(source.primary_image_index(), Some(options.as_opaque()))?
        };
        let out = CFMutableData::new(None, 0)?;
        // SAFETY: one image is promised and one added before finalizing; `out` is ours alone,
        // and read only once the destination that writes to it has gone.
        let written = unsafe {
            let to = CGImageDestination::with_data(&out, &CFString::from_static_str("public.png"), 1, None)?;
            to.add_image(&image, None);
            to.finalize()
        };
        written.then(|| out.to_vec())
    })
}
