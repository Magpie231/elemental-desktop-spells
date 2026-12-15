//! KTX2 container reader. Block-compressed payloads are uploaded to the GPU
//! exactly as stored; nothing is decoded on the CPU.

use ash::vk;

use crate::gpu::{Gpu, Image, Res};

const MAGIC: [u8; 12] = [0xAB, b'K', b'T', b'X', b' ', b'2', b'0', 0xBB, b'\r', b'\n', 0x1A, b'\n'];

/// The formats the asset contract allows (PRODUCTION_BIBLE section 4).
pub fn allowed(format: vk::Format) -> bool {
    matches!(
        format,
        vk::Format::BC6H_UFLOAT_BLOCK
            | vk::Format::BC7_UNORM_BLOCK
            | vk::Format::BC7_SRGB_BLOCK
            | vk::Format::BC5_UNORM_BLOCK
            | vk::Format::BC4_UNORM_BLOCK
            | vk::Format::R8_UNORM
    )
}

#[derive(Debug, PartialEq)]
pub struct Level {
    pub offset: usize,
    pub len: usize,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, PartialEq)]
pub struct Header {
    pub format: vk::Format,
    pub w: u32,
    pub h: u32,
    pub levels: Vec<Level>,
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u64_at(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

/// Bytes a mip level of this format must occupy.
pub fn level_bytes(format: vk::Format, w: u32, h: u32) -> usize {
    match format {
        vk::Format::R8_UNORM => (w * h) as usize,
        vk::Format::BC4_UNORM_BLOCK => (w.div_ceil(4) * h.div_ceil(4) * 8) as usize,
        _ => (w.div_ceil(4) * h.div_ceil(4) * 16) as usize,
    }
}

pub fn parse(data: &[u8]) -> Res<Header> {
    if data.len() < 80 || data[..12] != MAGIC {
        return Err("not a KTX2 file".into());
    }
    let format = vk::Format::from_raw(u32_at(data, 12) as i32);
    let (w, h, depth, layers, faces, level_count, supercompression) =
        (u32_at(data, 20), u32_at(data, 24), u32_at(data, 28), u32_at(data, 32), u32_at(data, 36), u32_at(data, 40).max(1), u32_at(data, 44));
    if !allowed(format) {
        return Err(format!("format {format:?} is not one of BC6H/BC7/BC5/BC4/R8"));
    }
    if depth > 1 || layers > 1 || faces != 1 {
        return Err("only plain 2D textures are supported".into());
    }
    if supercompression != 0 {
        return Err(format!("supercompression scheme {supercompression} is not supported"));
    }
    if data.len() < 80 + level_count as usize * 24 {
        return Err("truncated level index".into());
    }
    let mut levels = Vec::with_capacity(level_count as usize);
    for i in 0..level_count as usize {
        let o = 80 + i * 24;
        let (offset, len) = (u64_at(data, o) as usize, u64_at(data, o + 8) as usize);
        let (lw, lh) = ((w >> i).max(1), (h >> i).max(1));
        if offset + len > data.len() || len != level_bytes(format, lw, lh) {
            return Err(format!("mip {i} has the wrong size for {lw}x{lh} {format:?}"));
        }
        levels.push(Level { offset, len, w: lw, h: lh });
    }
    Ok(Header { format, w, h, levels })
}

/// Read a KTX2 file and upload every mip level as stored.
pub fn load(gpu: &Gpu, path: &std::path::Path) -> Res<Image> {
    let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let hdr = parse(&data).map_err(|e| format!("{}: {e}", path.display()))?;
    let image = gpu.image(hdr.w, hdr.h, hdr.format, vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST, hdr.levels.len() as u32)?;
    let staging = gpu.buffer(data.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC, true)?;
    staging.write(0, &data);
    let regions: Vec<vk::BufferImageCopy> = hdr
        .levels
        .iter()
        .enumerate()
        .map(|(i, l)| {
            vk::BufferImageCopy::default()
                .buffer_offset(l.offset as u64)
                .image_subresource(vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).mip_level(i as u32).layer_count(1))
                .image_extent(vk::Extent3D { width: l.w, height: l.h, depth: 1 })
        })
        .collect();
    gpu.one_shot(|cmd| unsafe {
        gpu.transition(cmd, image.image, image.mips, vk::ImageLayout::UNDEFINED, vk::ImageLayout::TRANSFER_DST_OPTIMAL);
        gpu.device.cmd_copy_buffer_to_image(cmd, staging.buffer, image.image, vk::ImageLayout::TRANSFER_DST_OPTIMAL, &regions);
        gpu.transition(cmd, image.image, image.mips, vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL);
    })?;
    gpu.destroy_buffer(&staging);
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(format: u32, w: u32, h: u32, levels: u32, supercompression: u32) -> Vec<u8> {
        let fmt = vk::Format::from_raw(format as i32);
        let mut b = MAGIC.to_vec();
        for v in [format, 1, w, h, 0, 0, 1, levels, supercompression] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.resize(80 + levels as usize * 24, 0);
        // KTX2 stores the smallest mip first in the file.
        let mut offsets = vec![0usize; levels as usize];
        for i in (0..levels as usize).rev() {
            offsets[i] = b.len();
            let len = level_bytes(fmt, (w >> i).max(1), (h >> i).max(1));
            b.resize(b.len() + len, i as u8);
        }
        for i in 0..levels as usize {
            let len = level_bytes(fmt, (w >> i).max(1), (h >> i).max(1));
            b[80 + i * 24..88 + i * 24].copy_from_slice(&(offsets[i] as u64).to_le_bytes());
            b[88 + i * 24..96 + i * 24].copy_from_slice(&(len as u64).to_le_bytes());
        }
        b
    }

    #[test]
    fn parses_a_bc7_mip_chain() {
        let h = parse(&file(145, 1024, 512, 11, 0)).unwrap();
        assert_eq!((h.format, h.w, h.h, h.levels.len()), (vk::Format::BC7_UNORM_BLOCK, 1024, 512, 11));
        assert_eq!((h.levels[0].w, h.levels[0].h, h.levels[0].len), (1024, 512, 256 * 128 * 16));
        assert_eq!((h.levels[10].w, h.levels[10].h, h.levels[10].len), (1, 1, 16));
        assert!(h.levels[10].offset < h.levels[0].offset);
    }

    #[test]
    fn bc4_blocks_are_eight_bytes_and_r8_is_one_per_texel() {
        assert_eq!(parse(&file(139, 64, 64, 1, 0)).unwrap().levels[0].len, 16 * 16 * 8);
        assert_eq!(parse(&file(9, 256, 256, 1, 0)).unwrap().levels[0].len, 65536);
    }

    #[test]
    fn rejects_what_the_contract_bans() {
        // RGBA8 (an "8-bit PNG export" in a KTX wrapper), supercompressed data, truncation.
        assert!(parse(&file(37, 4, 4, 1, 0)).unwrap_err().contains("not one of"));
        assert!(parse(&file(145, 4, 4, 1, 2)).unwrap_err().contains("supercompression"));
        let mut f = file(145, 64, 64, 3, 0);
        f.truncate(f.len() - 8);
        assert!(parse(&f).is_err());
        assert!(parse(b"PNG").is_err());
    }
}
