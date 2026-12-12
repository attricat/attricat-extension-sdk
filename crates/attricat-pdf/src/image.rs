//! Images a document can draw. A JPEG is embedded as it is, without
//! decoding, so it costs no more memory than its bytes.

/// An image to add with [`Document::add_image`](crate::Document::add_image).
pub struct Image {
    pub(crate) width: u32,
    pub(crate) height: u32,
    components: u8,
    data: Vec<u8>,
}

impl Image {
    /// A baseline or progressive JPEG in gray, RGB or CMYK.
    pub fn jpeg(data: Vec<u8>) -> Result<Self, String> {
        if !data.starts_with(&[0xff, 0xd8]) {
            return Err("not a JPEG image".into());
        }
        let mut at = 2;
        while at + 4 <= data.len() {
            if data[at] != 0xff {
                return Err("the JPEG image is damaged".into());
            }
            let marker = data[at + 1];
            match marker {
                // Padding, and markers without a length.
                0xff => {
                    at += 1;
                    continue;
                }
                0x01 | 0xd0..=0xd8 => {
                    at += 2;
                    continue;
                }
                0xda | 0xd9 => break,
                _ => {}
            }
            let length = usize::from(u16::from_be_bytes([data[at + 2], data[at + 3]]));
            let frame = matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc);
            if frame {
                if length < 8 || at + 10 > data.len() {
                    break;
                }
                let precision = data[at + 4];
                let height = u32::from(u16::from_be_bytes([data[at + 5], data[at + 6]]));
                let width = u32::from(u16::from_be_bytes([data[at + 7], data[at + 8]]));
                let components = data[at + 9];
                if precision != 8 || !matches!(components, 1 | 3 | 4) {
                    return Err("only 8-bit gray, RGB and CMYK JPEG images are supported".into());
                }
                if width == 0 || height == 0 {
                    return Err("the JPEG image has no size".into());
                }
                return Ok(Self {
                    width,
                    height,
                    components,
                    data,
                });
            }
            at += 2 + length.max(2);
        }
        Err("the JPEG image has no frame header".into())
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// The image XObject.
    pub(crate) fn object(&self) -> Vec<u8> {
        let color_space = match self.components {
            1 => "/DeviceGray",
            3 => "/DeviceRGB",
            // CMYK JPEGs written by Adobe software store inverted values.
            _ => "/DeviceCMYK /Decode [1 0 1 0 1 0 1 0]",
        };
        let mut out = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace {color_space} /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
            self.width,
            self.height,
            self.data.len()
        )
        .into_bytes();
        out.extend_from_slice(&self.data);
        out.extend_from_slice(b"\nendstream");
        out
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The headers of a 3 by 2 RGB JPEG: enough to read its size.
    pub(crate) fn tiny_jpeg() -> Vec<u8> {
        let mut data = vec![0xff, 0xd8];
        // APP0 with a 16-byte payload.
        data.extend_from_slice(&[0xff, 0xe0, 0x00, 0x10]);
        data.extend_from_slice(b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
        // SOF0: 8 bits, height 2, width 3, three components.
        data.extend_from_slice(&[0xff, 0xc0, 0x00, 0x11, 0x08, 0x00, 0x02, 0x00, 0x03, 0x03]);
        data.extend_from_slice(&[1, 0x11, 0, 2, 0x11, 1, 3, 0x11, 1]);
        data.extend_from_slice(&[0xff, 0xda, 0x00, 0x02, 0xff, 0xd9]);
        data
    }

    #[test]
    fn reads_the_size_of_a_jpeg() {
        let image = Image::jpeg(tiny_jpeg()).unwrap();
        assert_eq!((image.width(), image.height()), (3, 2));
        assert!(String::from_utf8_lossy(&image.object()).contains("/DeviceRGB"));
    }

    #[test]
    fn refuses_what_it_cannot_embed() {
        assert!(Image::jpeg(b"\x89PNG\r\n".to_vec()).is_err());
        assert!(Image::jpeg(vec![0xff, 0xd8, 0xff, 0xd9]).is_err());
        let mut truncated = tiny_jpeg();
        truncated.truncate(8);
        assert!(Image::jpeg(truncated).is_err());
        let mut twelve_bit = tiny_jpeg();
        twelve_bit[24] = 12;
        assert!(Image::jpeg(twelve_bit).is_err());
    }
}
