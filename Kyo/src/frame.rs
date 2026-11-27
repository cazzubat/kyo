//! Import CPU backing stores published by Ladybird; no screenshots or polling.
use libipc_rust::wire::{DecodeError, Decoder, File as IpcFile};
use std::fs::File;
use std::io;
use std::os::unix::fs::FileExt;

/// Owns the received descriptor until the compositor retires this backing store.
#[derive(Debug)]
pub struct CpuBackingStore {
    file: File,
    pub width: u32,
    pub height: u32,
    format: u32,
    alpha: u32,
    byte_length: usize,
}

impl CpuBackingStore {
    /// Linux SharedImage: backing kind, bitmap validity, descriptor, size, format, alpha.
    pub fn decode(decoder: &mut Decoder<'_>) -> Result<Self, DecodeError> {
        if decoder.decode::<u8>()? != 0 {
            return Err(DecodeError::InvalidValue("expected CPU ShareableBitmap"));
        }
        if !decoder.decode::<bool>()? {
            return Err(DecodeError::InvalidValue("empty bitmap"));
        }
        let descriptor: IpcFile = decoder.decode()?;
        let width: i32 = decoder.decode()?;
        let height: i32 = decoder.decode()?;
        let format: u32 = decoder.decode()?;
        let alpha: u32 = decoder.decode()?;
        if width <= 0 || height <= 0 || width > 16384 || height > 16384 {
            return Err(DecodeError::InvalidValue("bitmap dimensions"));
        }
        if !(1..=4).contains(&format) || alpha > 1 {
            return Err(DecodeError::InvalidValue("bitmap format or alpha"));
        }
        let byte_length = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .filter(|bytes| *bytes <= 256 * 1024 * 1024)
            .ok_or(DecodeError::InvalidValue("bitmap exceeds memory limit"))?;
        let file = File::from(descriptor.0);
        let available = file
            .metadata()
            .map_err(|_| DecodeError::InvalidValue("bitmap descriptor"))?
            .len();
        if available < byte_length as u64 {
            return Err(DecodeError::InvalidValue("truncated bitmap backing file"));
        }
        Ok(Self {
            file,
            width: width as u32,
            height: height as u32,
            format,
            alpha,
            byte_length,
        })
    }

    /// Call only while holding the compositor's published front buffer. The caller
    /// must release the previous buffer after this copy, never before it.
    pub fn copy_rgba(&self) -> io::Result<Vec<u8>> {
        let mut pixels = vec![0; self.byte_length];
        self.file.read_exact_at(&mut pixels, 0)?;
        for pixel in pixels.as_chunks_mut::<4>().0 {
            if self.format <= 2 {
                pixel.swap(0, 2);
            }
            if self.format == 1 || self.format == 3 {
                pixel[3] = 255;
            } else if self.alpha == 0 {
                let alpha = u32::from(pixel[3]);
                for channel in &mut pixel[..3] {
                    *channel = (u32::from(*channel) * 255 + alpha / 2)
                        .checked_div(alpha)
                        .unwrap_or(0)
                        .min(255) as u8;
                }
            }
        }
        Ok(pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libipc_rust::{Attachment, wire::Encoder};
    use std::os::fd::{FromRawFd, OwnedFd};

    fn backing(length: u64, width: i32, format: u32) -> Result<CpuBackingStore, DecodeError> {
        // SAFETY: constant NUL-terminated name, valid flags; ownership is adopted once.
        let fd = unsafe { libc::memfd_create(c"kyo-frame-test".as_ptr(), libc::MFD_CLOEXEC) };
        assert!(fd >= 0);
        let descriptor = unsafe { OwnedFd::from_raw_fd(fd) };
        let file = File::from(descriptor);
        file.set_len(length).unwrap();
        if length >= 4 {
            file.write_all_at(&[3, 2, 1, 0], 0).unwrap();
        }
        let mut e = Encoder::new();
        e.encode(&0_u8).unwrap();
        e.encode(&true).unwrap();
        // IPC files are carried out of band; their order is part of the protocol.
        e.append_attachment(Attachment::from_fd(file.into()).unwrap());
        e.encode(&width).unwrap();
        e.encode(&1_i32).unwrap();
        e.encode(&format).unwrap();
        e.encode(&0_u32).unwrap();
        let (bytes, descriptors) = e.finish();
        CpuBackingStore::decode(&mut Decoder::new(&bytes, descriptors))
    }

    #[test]
    fn imports_descriptor_and_converts_bgrx_without_mutating_shared_memory() {
        let image = backing(4, 1, 1).unwrap();
        assert_eq!(image.copy_rgba().unwrap(), [1, 2, 3, 255]);
        let mut original = [0; 4];
        image.file.read_exact_at(&mut original, 0).unwrap();
        assert_eq!(original, [3, 2, 1, 0]);
    }

    #[test]
    fn converts_premultiplied_alpha_and_clears_transparent_color() {
        let image = backing(4, 1, 2).unwrap();
        image.file.write_all_at(&[32, 16, 8, 128], 0).unwrap();
        assert_eq!(image.copy_rgba().unwrap(), [16, 32, 64, 128]);
        image.file.write_all_at(&[10, 20, 30, 0], 0).unwrap();
        assert_eq!(image.copy_rgba().unwrap(), [0, 0, 0, 0]);
    }

    #[test]
    fn refuses_truncated_files_and_invalid_dimensions_or_formats() {
        assert!(backing(3, 1, 1).is_err());
        assert!(backing(4, -1, 1).is_err());
        assert!(backing(4, 16385, 1).is_err());
        assert!(backing(4, 1, 99).is_err());
    }
}
