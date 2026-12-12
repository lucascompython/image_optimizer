use super::*;
use zune_imageprocs::auto_orient::AutoOrient;

/// Two watermarked, metadata-free AVIFs from a single JPEG decode.
pub struct Previews {
    pub width: usize,
    pub height: usize,
    pub preview: Vec<u8>,
    pub thumbnail: Vec<u8>,
}

/// Constrain the watermark to the central half of the photo while preserving aspect ratio.
pub fn jpeg_previews(
    jpeg: &[u8],
    watermark: &Watermark,
    options: ProcessingOptions,
    thumbnail_width: usize,
) -> Result<Previews, ProcessingError> {
    let limits = DecoderOptions::default()
        .set_max_width(12000)
        .set_max_height(12000);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(jpeg), limits);
    decoder
        .decode_headers()
        .map_err(|_| ProcessingError::Decode("Invalid JPEG".into()))?;
    let (w, h) = decoder.dimensions().ok_or(ProcessingError::Resize)?;
    if w.min(h) == 0 || w * h > 80_000_000 || w.max(h) > 10 * w.min(h) {
        return Err(ProcessingError::Resize);
    }
    let mut photo =
        Image::from_decoder(decoder).map_err(|e| ProcessingError::Decode(e.to_string()))?;
    AutoOrient
        .execute(&mut photo)
        .map_err(|_| ProcessingError::Resize)?;
    let resize = |img: &mut Image, width, height| {
        Resize::new(width, height, ResizeAlg::Convolution(options.filter_type))
            .execute(img)
            .map_err(|_| ProcessingError::Resize)
    };
    let (w, h) = photo.dimensions();
    let width = w.min(options.target_width.max(1));
    let height = (h * width / w).max(1);
    resize(&mut photo, width, height)?;
    photo
        .convert_color(ColorSpace::RGBA)
        .map_err(|_| ProcessingError::ColorConversion)?;
    let mut logo = watermark.image.clone();
    logo.convert_color(ColorSpace::RGBA)
        .map_err(|_| ProcessingError::Watermark)?;
    let (lw, lh) = logo.dimensions();
    let scale = (width as f64 / lw as f64).min(height as f64 / lh as f64) * 0.5;
    let (lw, lh) = (
        ((lw as f64 * scale) as usize).max(1),
        ((lh as f64 * scale) as usize).max(1),
    );
    resize(&mut logo, lw, lh)?;
    Composite::new(
        &logo,
        CompositeMethod::Over,
        ((width - lw) / 2, (height - lh) / 2),
    )
    .execute(&mut photo)
    .map_err(|_| ProcessingError::Watermark)?;
    photo
        .convert_color(ColorSpace::RGB)
        .map_err(|_| ProcessingError::ColorConversion)?;
    let encode = |img: &Image| {
        let mut bytes = Vec::new();
        AvifEncoder::new_with_options(AvifOptions {
            speed: options.avif_speed.clamp(1, 10),
            ..Default::default()
        })
        .encode(img, &mut bytes)
        .map_err(|_| ProcessingError::Encode)?;
        Ok::<_, ProcessingError>(bytes)
    };
    let preview = encode(&photo)?;
    let tw = thumbnail_width.clamp(1, width);
    resize(&mut photo, tw, (height * tw / width).max(1))?;
    Ok(Previews {
        width,
        height,
        preview,
        thumbnail: encode(&photo)?,
    })
}
