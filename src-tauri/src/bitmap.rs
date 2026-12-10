//! Offer the original PNG and a bottom-up Windows DIB for editors that only
//! understand bitmap paste. Composite transparency onto white for 24-bit DIB.
use super::Screenshot;
use base64::{engine::general_purpose::STANDARD, Engine};
const BAD: &str = "Не удалось подготовить скриншот для вставки.";

impl Screenshot {
    pub(crate) fn clipboard_bytes(&self) -> Result<(Vec<u8>, Vec<u8>), String> {
        // Screenshot is constructed only after bounded PNG validation.
        let bytes = STANDARD.decode(self.0.as_bytes()).map_err(|_| BAD)?;
        let mut decoder = png::Decoder::new(bytes.as_slice());
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        decoder.set_ignore_text_chunk(true);
        decoder.set_ignore_iccp_chunk(true);
        let mut reader = decoder.read_info().map_err(|_| BAD)?;
        let mut pixels = vec![0; reader.output_buffer_size()];
        let frame = reader.next_frame(&mut pixels).map_err(|_| BAD)?;
        let (w, h) = (frame.width as usize, frame.height as usize);
        let stride = (w * 3 + 3) & !3;
        let mut dib = vec![0; 40 + stride * h];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib[4..8].copy_from_slice(&frame.width.to_le_bytes());
        dib[8..12].copy_from_slice(&frame.height.to_le_bytes());
        dib[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib[14..16].copy_from_slice(&24u16.to_le_bytes());
        dib[20..24].copy_from_slice(&((stride * h) as u32).to_le_bytes());
        let channels = frame.color_type.samples();
        if frame.bit_depth != png::BitDepth::Eight
            || frame.line_size != w * channels
            || frame.color_type == png::ColorType::Indexed
        {
            return Err(BAD.into());
        }
        for (row, output) in pixels[..frame.buffer_size()]
            .chunks_exact(frame.line_size)
            .zip(dib[40..].chunks_exact_mut(stride).rev())
        {
            for (p, bgr) in row.chunks_exact(channels).zip(output.chunks_exact_mut(3)) {
                let (r, g, b, a) = match *p {
                    [v] => (v, v, v, 255),
                    [v, a] => (v, v, v, a),
                    [r, g, b] => (r, g, b, 255),
                    [r, g, b, a] => (r, g, b, a),
                    _ => return Err(BAD.into()),
                };
                let blend = |v: u8| (255 - ((255 - u32::from(v)) * u32::from(a) + 127) / 255) as u8;
                bgr.copy_from_slice(&[blend(b), blend(g), blend(r)]);
            }
        }
        Ok((bytes, dib))
    }
}
#[test]
fn png_preserved_and_dib_is_bottom_up_padded_bgr() {
    let mut bytes = vec![];
    let mut enc = png::Encoder::new(&mut bytes, 1, 2);
    enc.set_color(png::ColorType::Rgba);
    enc.write_header()
        .unwrap()
        .write_image_data(&[255, 0, 0, 255, 0, 0, 255, 128])
        .unwrap();
    let shot: Screenshot =
        serde_json::from_value(serde_json::json!(STANDARD.encode(&bytes))).unwrap();
    let (png, dib) = shot.clipboard_bytes().unwrap();
    assert_eq!(png, bytes);
    assert_eq!(&dib[40..], &[255, 127, 127, 0, 0, 0, 255, 0]);
}
