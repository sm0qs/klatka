use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;

use nkscan::scan::profile::Film;
use serde::Deserialize;
use tiff::TiffResult;
use tiff::encoder::colortype::{ColorType, Gray16, RGB16};
use tiff::encoder::{Compression, DeflateLevel, Predictor, Rational, TiffEncoder};
use tiff::tags::{ResolutionUnit, Tag};

use super::{Crop, Scan, luminance};

/// The colour spaces the app shows RGB and gray pictures in.
const SRGB: &[u8] = include_bytes!("../../profiles/sRGB-v2-magic.icc");
const SGREY: &[u8] = include_bytes!("../../profiles/sGrey-v2-magic.icc");

/// How a scan looks on screen, and so how it is saved.
#[derive(Deserialize)]
pub struct Frame {
	/// The number of its window, from 0.
	pub index: usize,
	/// Clockwise quarter turns.
	turns: i32,
	crop: Crop,
	/// The samples shown as the ends of the range, as answered by [`Scan::levels`].
	levels: [[u16; 2]; 7],
}

/// Saves the scan as a 16-bit positive TIFF: gray for B&W film, else RGB.
pub fn save(
	scan: &Scan,
	frame: &Frame,
	film: Film,
	film_stock: &str,
	path: &Path,
) -> TiffResult<()> {
	let [left, top, right, bottom] = scan.edges(&frame.crop);
	let (across, down) = (right - left, bottom - top);
	let turns = frame.turns.rem_euclid(4);
	let (width, height) = if turns % 2 == 0 {
		(across, down)
	} else {
		(down, across)
	};

	let levels = match film {
		Film::Negative => &frame.levels[..3],
		Film::MonochromeNegative => &frame.levels[3..4],
		_ => &frame.levels[4..],
	};
	let tables: Vec<_> = levels.iter().map(|&l| table(l, film)).collect();
	let mut pixels = Vec::with_capacity(width * height * tables.len());
	for y in 0..height {
		for x in 0..width {
			let (col, row) = match turns {
				0 => (x, y),
				1 => (y, down - 1 - x),
				2 => (across - 1 - x, down - 1 - y),
				_ => (across - 1 - y, x),
			};
			let pixel = &scan.pixels[3 * ((top + row) * scan.width + left + col)..][..3];
			if let [gray] = &tables[..] {
				pixels.push(gray[usize::from(luminance(pixel))]);
			} else {
				pixels.extend(tables.iter().zip(pixel).map(|(t, &v)| t[usize::from(v)]));
			}
		}
	}

	// Written aside first, so a failure doesn't ruin the file being replaced
	let part = path.with_extension("part");
	let size = (width as u32, height as u32);
	let film_description = match film {
		Film::Negative => "Colour negative",
		Film::MonochromeNegative => "B&W negative",
		_ => "Positive",
	};
	let stock = film_stock.trim();
	let description = if stock.is_empty() {
		film_description.to_owned()
	} else {
		format!("{film_description}; Film stock: {stock}")
	};
	if tables.len() == 1 {
		write::<Gray16>(&part, size, scan, (&description, SGREY), &pixels)?;
	} else {
		write::<RGB16>(&part, size, scan, (&description, SRGB), &pixels)?;
	}
	fs::rename(part, path)?;
	Ok(())
}

/// The saved value of every sample, as `table` in src/lib/film.ts.
fn table([low, high]: [u16; 2], film: Film) -> Vec<u16> {
	let (low, high) = (f64::from(low.max(1)), f64::from(high.max(1)));
	let range = if high > low { (high / low).ln() } else { 1.0 };
	(0..=u16::MAX)
		.map(|v| {
			let v = f64::from(v);
			let shown = if film != Film::Positive {
				(high / v.max(1.0)).ln() / range
			} else if v / high <= 0.0031308 {
				12.92 * v / high
			} else {
				1.055 * (v / high).powf(1.0 / 2.4) - 0.055
			};
			(65535.0 * shown).round() as u16
		})
		.collect()
}

fn write<C: ColorType<Inner = u16>>(
	path: &Path,
	(width, height): (u32, u32),
	scan: &Scan,
	(description, profile): (&str, &[u8]),
	pixels: &[u16],
) -> TiffResult<()> {
	let mut file = BufWriter::new(File::create(path)?);
	let mut tiff = TiffEncoder::new(&mut file)?
		.with_compression(Compression::Deflate(DeflateLevel::Fast))
		.with_predictor(Predictor::Horizontal);
	let mut image = tiff.new_image::<C>(width, height)?;
	let dpi = Rational {
		n: scan.resolution.into(),
		d: 1,
	};
	image.resolution(ResolutionUnit::Inch, dpi);
	let software = concat!("klatka ", env!("CARGO_PKG_VERSION"));
	for (tag, text) in [
		(Tag::Make, scan.make.as_str()),
		(Tag::Model, &scan.model),
		(Tag::Software, software),
		(Tag::DateTime, &scan.time),
		(Tag::ImageDescription, description),
	] {
		image.encoder().write_tag(tag, text)?;
	}
	image.encoder().write_tag(Tag::IccProfile, profile)?;
	image.write_data(pixels)?;
	file.flush()?;
	file.get_ref().sync_all()?;
	Ok(())
}

#[cfg(test)]
mod tests {
	use std::io::BufReader;

	use tiff::decoder::{Decoder, DecodingResult};

	use super::*;

	#[test]
	fn crops_and_turns() {
		// Pixels 0 to 11, of which the crop keeps 5 6 7 above 9 10 11
		let samples = |n: u16| [1000 * n + 1000, 1000 * n + 1300, 1000 * n + 1600];
		let scan = Scan {
			width: 4,
			height: 3,
			resolution: 4000,
			pixels: (0..12).flat_map(samples).collect(),
			base: None,
			make: "Nikon".into(),
			model: "LS-50 ED".into(),
			time: "2026:01:02 03:04:05".into(),
		};
		let levels = [1, 13000];
		let table = table(levels, Film::Negative);
		let path = std::env::temp_dir().join("klatka-crops-and-turns.tiff");

		for (turns, size, expected) in [
			(0, (3, 2), [5, 6, 7, 9, 10, 11]),
			(1, (2, 3), [9, 5, 10, 6, 11, 7]),
			(2, (3, 2), [11, 10, 9, 7, 6, 5]),
			(-1, (2, 3), [7, 11, 6, 10, 5, 9]),
		] {
			let frame = Frame {
				index: 0,
				turns,
				crop: Crop {
					left: 0.25,
					top: 1.0 / 3.0,
					right: 1.0,
					bottom: 1.0,
				},
				levels: [levels; 7],
			};
			save(&scan, &frame, Film::Negative, "", &path).unwrap();

			let mut file = Decoder::new(BufReader::new(File::open(&path).unwrap())).unwrap();
			assert_eq!(file.dimensions().unwrap(), size, "{turns} turns");
			assert_eq!(file.get_tag_u8_vec(Tag::IccProfile).unwrap(), SRGB);
			assert_eq!(file.get_tag_ascii_string(Tag::Model).unwrap(), "LS-50 ED");
			let DecodingResult::U16(pixels) = file.read_image().unwrap() else {
				panic!("not 16-bit");
			};
			let expected: Vec<_> = expected
				.into_iter()
				.flat_map(samples)
				.map(|v| table[usize::from(v)])
				.collect();
			assert_eq!(pixels, expected, "{turns} turns");
		}
		fs::remove_file(path).unwrap();
	}
}
