//! Job thumbnails: line drawings of cabinets and kitchens, made ahead of time and embedded with their counts by `catalog`, each showing about as many cabinets of each type as the job it stands for.

mod catalog;

use std::collections::{BTreeMap, HashMap};
use std::io::Cursor;

use eframe::egui::{
    Color32, ColorImage, Context, TextureHandle, TextureId, TextureOptions, Vec2, vec2,
};
use image_webp::{DecodingError, WebPDecoder};
use uuid::Uuid;

use self::catalog::{ACCENT, THUMBNAILS, TYPES};
use crate::theme::Drawing;

/// The size a thumbnail is shown at. Its image has twice the pixels each way, for high-density screens.
pub const SIZE: Vec2 = vec2(228.0, 140.0);

pub struct Thumbnail {
    /// How many cabinets of each of [`TYPES`] it shows.
    cabinets: [u32; TYPES.len()],
    /// Drawn in black ink on white paper, with one piece in [`ACCENT`].
    webp: &'static [u8],
}

/// Thumbnails decoded and recoloured to the theme they were last shown in.
#[derive(Default)]
pub struct Thumbnails {
    drawing: Option<Drawing>,
    textures: HashMap<usize, Option<TextureHandle>>,
}

impl Thumbnails {
    /// The thumbnail of a job with `cabinets` (how many it has of each type) in `drawing`'s colours, or `None` when it has no cabinets.
    pub fn texture(
        &mut self,
        ctx: &Context,
        drawing: Drawing,
        job: Uuid,
        cabinets: &BTreeMap<String, u32>,
    ) -> Option<TextureId> {
        let index = pick(job, cabinets)?;
        if self.drawing != Some(drawing) {
            self.textures.clear();
            self.drawing = Some(drawing);
        }
        self.textures
            .entry(index)
            .or_insert_with(|| {
                let image = decode(THUMBNAILS.get(index)?.webp, drawing).ok()?;
                Some(ctx.load_texture(format!("thumbnail-{index}"), image, TextureOptions::LINEAR))
            })
            .as_ref()
            .map(TextureHandle::id)
    }
}

/// The index in [`THUMBNAILS`] of the thumbnail for a job with `cabinets`.
///
/// Thumbnails closest to the job's count of each type are candidates, and the job's ID picks among them, so jobs with the same cabinets look different. Bigger jobs draw from a wider ring: one cabinet further for every ten. A job keeps its thumbnail through edits for as long as that thumbnail stays a candidate.
fn pick(job: Uuid, cabinets: &BTreeMap<String, u32>) -> Option<usize> {
    let wanted = count(cabinets);
    let total = wanted.iter().copied().map(u64::from).sum::<u64>();
    if total == 0 {
        return None;
    }
    let distance = |t: &Thumbnail| -> u64 {
        t.cabinets
            .iter()
            .zip(wanted)
            .map(|(&a, b)| u64::from(a.abs_diff(b)))
            .sum()
    };
    let reach = THUMBNAILS.iter().map(distance).min()? + total / 10;
    let (high, low) = job.as_u64_pair();
    let seed = mix(high ^ mix(low));
    THUMBNAILS
        .iter()
        .enumerate()
        .filter(|(_, t)| distance(t) <= reach)
        .max_by_key(|&(i, _)| mix(seed ^ i as u64))
        .map(|(i, _)| i)
}

/// Cabinets counted by [`TYPES`]. A type the thumbnails don't draw counts as the first, base.
fn count(cabinets: &BTreeMap<String, u32>) -> [u32; TYPES.len()] {
    let mut counts = [0u32; TYPES.len()];
    for (cabinet_type, &n) in cabinets {
        let known = TYPES
            .iter()
            .position(|t| t.eq_ignore_ascii_case(cabinet_type.trim()));
        if let Some(c) = counts.get_mut(known.unwrap_or(0)) {
            *c = c.saturating_add(n);
        }
    }
    counts
}

/// SplitMix64's finaliser: every bit of `z` affects every bit of the result.
fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn decode(webp: &[u8], drawing: Drawing) -> Result<ColorImage, DecodingError> {
    let mut decoder = WebPDecoder::new(Cursor::new(webp))?;
    let (width, height) = decoder.dimensions();
    let mut bytes = vec![
        0;
        decoder
            .output_buffer_size()
            .ok_or(DecodingError::ImageTooLarge)?
    ];
    decoder.read_image(&mut bytes)?;
    let channels = if decoder.has_alpha() { 4 } else { 3 };
    let pixels = bytes
        .chunks_exact(channels)
        .map(|p| {
            p.first_chunk()
                .map_or(Color32::TRANSPARENT, |&rgb| recolor(rgb, drawing))
        })
        .collect();
    Ok(ColorImage::new([width as usize, height as usize], pixels))
}

/// Splits a pixel into its shares of black ink, white paper and [`ACCENT`], and mixes `drawing`'s colours in the same shares.
fn recolor(pixel: [u8; 3], drawing: Drawing) -> Color32 {
    let unit = |c: [u8; 3]| c.map(|v| f32::from(v) / 255.0);
    let (p, a) = (unit(pixel), unit(ACCENT));
    let mean = |c: [f32; 3]| c.iter().sum::<f32>() / 3.0;
    let (p_mean, a_mean) = (mean(p), mean(a));
    // Ink is black and paper is grey-free, so whatever strays from grey is accent.
    let (p_hue, a_hue) = (p.map(|v| v - p_mean), a.map(|v| v - a_mean));
    let dot = |x: [f32; 3], y: [f32; 3]| x.iter().zip(y).map(|(u, v)| u * v).sum::<f32>();
    let accent = (dot(p_hue, a_hue) / dot(a_hue, a_hue)).clamp(0.0, 1.0);
    let paper = (p_mean - accent * a_mean).clamp(0.0, 1.0 - accent);
    let ink = 1.0 - accent - paper;
    let channel = |c: fn(&Color32) -> u8| {
        let mixed = ink * f32::from(c(&drawing.ink))
            + paper * f32::from(c(&drawing.paper))
            + accent * f32::from(c(&drawing.accent));
        mixed.round() as u8
    };
    Color32::from_rgb(
        channel(Color32::r),
        channel(Color32::g),
        channel(Color32::b),
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    fn job(n: u128) -> Uuid {
        Uuid::from_u128(n.wrapping_mul(0x9e37_79b9_7f4a_7c15_f39c_c060_5ced_c834))
    }

    fn shown(index: Option<usize>) -> [u32; TYPES.len()] {
        index.and_then(|i| THUMBNAILS.get(i)).unwrap().cabinets
    }

    fn cabinets(counts: &[(&str, u32)]) -> BTreeMap<String, u32> {
        counts.iter().map(|&(t, n)| (t.into(), n)).collect()
    }

    #[test]
    fn every_thumbnail_is_twice_its_shown_size() {
        for (i, t) in THUMBNAILS.iter().enumerate() {
            let size = WebPDecoder::new(Cursor::new(t.webp)).unwrap().dimensions();
            assert_eq!(
                size,
                (2 * SIZE.x as u32, 2 * SIZE.y as u32),
                "thumbnail {i}"
            );
        }
    }

    #[test]
    fn one_cabinet_shows_one_cabinet_of_its_type() {
        for (slot, cabinet_type) in TYPES.iter().enumerate() {
            let mut one = [0; TYPES.len()];
            one[slot] = 1;
            for n in 0..20 {
                assert_eq!(
                    shown(pick(job(n), &cabinets(&[(cabinet_type, 1)]))),
                    one,
                    "{cabinet_type}"
                );
            }
        }
    }

    #[test]
    fn jobs_with_the_same_cabinets_look_different() {
        let base = cabinets(&[("base", 1)]);
        let picked: BTreeSet<_> = (0..20).map(|n| pick(job(n), &base)).collect();
        assert!(picked.len() > 5, "{picked:?}");
    }

    #[test]
    fn a_growing_kitchen_shows_more_cabinets() {
        let small = cabinets(&[("base", 2), ("wall", 1)]);
        let large = cabinets(&[("base", 12), ("wall", 8), ("tall", 2)]);
        for n in 0..20 {
            assert_eq!(shown(pick(job(n), &small)), [2, 1, 0, 0]);
            let [base, wall, tall, vanity] = shown(pick(job(n), &large));
            assert!(
                base + wall + tall >= 15 && vanity == 0,
                "{:?}",
                [base, wall, tall]
            );
        }
    }

    #[test]
    fn legacy_types_still_match_and_unknown_types_count_as_base() {
        for n in 0..20 {
            assert_eq!(
                shown(pick(job(n), &cabinets(&[("Vanity ", 1)]))),
                [0, 0, 0, 1]
            );
            let picked = pick(job(n), &cabinets(&[("base", 3)]));
            assert_eq!(
                pick(job(n), &cabinets(&[("Base ", 1), ("drawer base", 2)])),
                picked
            );
        }
        assert_eq!(pick(job(0), &BTreeMap::new()), None);
    }

    #[test]
    fn ink_paper_and_accent_take_the_drawings_colours() {
        let drawing = Drawing {
            ink: Color32::from_rgb(0xec, 0xec, 0xec),
            paper: Color32::from_rgb(0x1b, 0x1b, 0x1b),
            accent: Color32::from_rgb(0x5c, 0x51, 0x89),
        };
        assert_eq!(recolor([0, 0, 0], drawing), drawing.ink);
        assert_eq!(recolor([255, 255, 255], drawing), drawing.paper);
        assert_eq!(recolor(ACCENT, drawing), drawing.accent);
        let half_accent = ACCENT.map(|v| ((u16::from(v) + 255) / 2) as u8);
        assert_eq!(
            recolor(half_accent, drawing),
            Color32::from_rgb(0x3c, 0x36, 0x52)
        );
    }
}
