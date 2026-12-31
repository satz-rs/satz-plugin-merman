//! PngValidator: actual header validity and complete incremental PNG decoding
//! without a policy size or decoder-memory allowance.

pub(crate) const SIGNATURE: [u8; 8] = *b"\x89PNG\r\n\x1a\n";

fn invalid(cause: String) -> String {
    format!("invalid PNG: {cause}")
}

/// Width and height from the signature and leading `IHDR` chunk.
fn header(bytes: &[u8]) -> Result<(u32, u32), String> {
    if bytes.get(..8) != Some(&SIGNATURE[..]) {
        return Err(invalid("bad signature".into()));
    }
    let ihdr = bytes
        .get(8..24)
        .filter(|h| &h[4..8] == b"IHDR")
        .ok_or_else(|| invalid("missing IHDR header".into()))?;
    let field =
        |at: usize| u32::from_be_bytes([ihdr[at], ihdr[at + 1], ihdr[at + 2], ihdr[at + 3]]);
    Ok((field(8), field(12)))
}

/// Checks guest PNG bytes and returns `(width, height)`.
pub(crate) fn validate(bytes: &[u8]) -> Result<(u32, u32), String> {
    let (width, height) = header(bytes)?;
    if width == 0 || height == 0 {
        return Err(invalid("dimensions must be positive".into()));
    }
    let decode = |cause: String| invalid(format!("does not decode: {cause}"));
    let mut decoder = ::png::Decoder::new_with_limits(
        std::io::Cursor::new(bytes),
        ::png::Limits { bytes: usize::MAX },
    );
    decoder.set_ignore_text_chunk(true);
    let mut reader = decoder.read_info().map_err(|e| decode(e.to_string()))?;
    if reader.info().animation_control.is_some() {
        return Err(invalid("animated PNG is not a static diagram".into()));
    }
    // The decoder checks actual row/frame representation. Decode every row,
    // including each Adam7 pass, while retaining only its working row buffers.
    while reader
        .next_row()
        .map_err(|e| decode(e.to_string()))?
        .is_some()
    {}
    reader.finish().map_err(|e| decode(e.to_string()))?;
    Ok((width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Encodes a real RGBA PNG of the given size.
    fn encode(width: u32, height: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = ::png::Encoder::new(&mut out, width, height);
        encoder.set_color(::png::ColorType::Rgba);
        encoder.set_depth(::png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("write_header should succeed");
        writer
            .write_image_data(&vec![0x7f; (width * height * 4) as usize])
            .expect("write_image_data should succeed");
        writer.finish().expect("finish writing output");
        out
    }

    /// Signature plus an IHDR claiming `width` x `height`, nothing else.
    fn header_only(width: u32, height: u32) -> Vec<u8> {
        let mut out = SIGNATURE.to_vec();
        out.extend_from_slice(&13u32.to_be_bytes());
        out.extend_from_slice(b"IHDR");
        out.extend_from_slice(&width.to_be_bytes());
        out.extend_from_slice(&height.to_be_bytes());
        out.extend_from_slice(&[8, 6, 0, 0, 0]);
        out.extend_from_slice(&0u32.to_be_bytes());
        out
    }

    #[test]
    fn valid_image_passes_and_reports_its_size() {
        assert_eq!(validate(&encode(3, 2)), Ok((3, 2)));
    }

    #[test]
    fn bad_signature_fails() {
        let mut png = encode(1, 1);
        png[1] = b'X';
        let cause = validate(&png).expect_err("invalid input must be rejected");
        assert!(cause.contains("signature"), "{cause}");
    }

    #[test]
    fn real_image_above_retired_side_limit_decodes() {
        for (w, h) in [(8193, 1), (1, 8193)] {
            assert_eq!(validate(&encode(w, h)), Ok((w, h)));
        }
    }

    #[test]
    fn real_image_above_retired_pixel_and_decoded_byte_limits_decodes() {
        use std::io::Write;
        let (width, height) = (4097, 4096);
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("write_header should succeed");
        {
            let mut stream = writer
                .stream_writer()
                .expect("stream_writer should succeed");
            let row = vec![0x7f; width as usize * 4];
            for _ in 0..height {
                stream.write_all(&row).expect("write bytes");
            }
            stream.finish().expect("finish writing output");
        }
        writer.finish().expect("finish writing output");
        assert_eq!(validate(&out), Ok((width, height)));
    }

    #[test]
    fn truncated_data_fails() {
        let png = encode(16, 16);
        let cause = validate(&png[..png.len() - 20]).expect_err("invalid input must be rejected");
        assert!(cause.contains("decode"), "{cause}");
        assert!(validate(&png[..12]).is_err());
    }

    #[test]
    fn zero_dimensions_bad_crc_and_header_only_are_invalid_results() {
        for bytes in [header_only(0, 1), header_only(8193, 1), header_only(1, 0)] {
            assert!(validate(&bytes).is_err(), "{bytes:?}");
        }
        let mut corrupt = encode(1, 1);
        corrupt[29] ^= 1;
        assert!(validate(&corrupt).is_err());
    }

    #[test]
    fn complete_adam7_data_and_final_chunk_crc_are_checked() {
        let mut image = encode(1, 1);
        image[28] = 1; // One pixel occupies only the first Adam7 pass.
        let mut crc = !0u32;
        for byte in &image[12..29] {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
        image[29..33].copy_from_slice(&(!crc).to_be_bytes());
        assert_eq!(validate(&image), Ok((1, 1)));
        let last = image.len() - 1;
        image[last] ^= 1;
        assert!(validate(&image).is_err());
    }

    #[test]
    fn valid_encoded_output_above_retired_64_mib_decodes() {
        use std::io::Write;
        let (width, height) = (4097, 4096);
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::NoCompression);
        let mut writer = encoder.write_header().expect("write_header should succeed");
        {
            let mut stream = writer
                .stream_writer()
                .expect("stream_writer should succeed");
            let row = vec![0x7f; width as usize * 4];
            for _ in 0..height {
                stream.write_all(&row).expect("write bytes");
            }
            stream.finish().expect("finish writing output");
        }
        writer.finish().expect("finish writing output");
        assert!(out.len() > 67_108_864);
        assert_eq!(validate(&out), Ok((width, height)));
    }
}
