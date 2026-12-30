pub mod commands;
mod edges;
mod preview;
mod save;
mod scan;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use nkscan::device;
use nkscan::error::Error;
use nkscan::protocol::data::PerfInformation;
use nkscan::protocol::sense::Intervention;
use nkscan::protocol::window::Channel as Band;
use nkscan::scan::autoexpose::Exposures;
use nkscan::scan::pass::Pass;
use nkscan::scan::profile::Film;
use nkscan::session::Session;
use serde::Deserialize;
use tauri::{AppHandle, Manager};

#[derive(Default)]
pub struct Scanner(Mutex<Connection>);

/// The open session and what the preview measured, kept between commands.
#[derive(Default)]
struct Connection {
	session: Option<Session>,
	strip: Option<Strip>,
}

/// The last scan of each window, by its number (from 0); kept until the next strip is previewed.
/// Kept apart from the [`Connection`], so scans can be saved while the scanner works.
static SCANS: Mutex<BTreeMap<usize, Arc<Scan>>> = Mutex::new(BTreeMap::new());

/// A scan at full resolution: raw 16-bit RGB pixels row by row, the strip running left to right.
struct Scan {
	width: usize,
	height: usize,
	/// In dpi.
	resolution: u16,
	pixels: Vec<u16>,
	/// The red, green and blue of the strip's clear film base at this scan's exposures, if measured.
	base: Option<[u16; 3]>,
	/// The scanner's vendor and product names.
	make: String,
	model: String,
	/// When it was scanned, as a TIFF DateTime.
	time: String,
}

/// The share of samples left out at each end of the levels, as `CLIP` in src/lib/film.ts.
const CLIP: f64 = 0.001;
/// What the densities of a colour negative's red, green and blue are multiplied by, as its layers
/// differ in contrast: without this grays turn blue. Fixed, so film stocks keep their differences.
// shortcut: averages of published film curves; a gray card scanned on this unit would give its own
const GAINS: [f64; 3] = [1.08, 1.0, 0.92];
/// The highest density over the base that is still made black.
const MAX_BLACK: f64 = 0.3;
/// The least and greatest density range spread from black to white.
const RANGE: (f64, f64) = (0.9, 2.0);
/// How many times brighter than the base a scan may be before the base is distrusted.
const BASE_TOLERANCE: f64 = 1.1;

/// The part of a scan to keep, as shares of its width and height, before turning.
#[derive(Deserialize)]
pub struct Crop {
	left: f64,
	top: f64,
	right: f64,
	bottom: f64,
}

impl Scan {
	/// The left, top, right and bottom of `crop` in pixels.
	fn edges(&self, crop: &Crop) -> [usize; 4] {
		let edge = |share: f64, size: usize| (share * size as f64).round() as usize;
		[
			edge(crop.left, self.width),
			edge(crop.top, self.height),
			edge(crop.right, self.width),
			edge(crop.bottom, self.height),
		]
	}

	/// The samples shown as the ends of the range within `crop`: of red, green and blue as a colour
	/// negative, of [`luminance`] as a B&W one, and of red, green and blue as a slide. [`CLIP`] of
	/// the samples at each end and the crop's outermost 2% on each side are left out.
	fn levels(&self, crop: &Crop) -> [[u16; 2]; 7] {
		let [left, top, right, bottom] = self.edges(crop);
		let (x, y) = ((right - left) / 50, (bottom - top) / 50);
		let [left, top, right, bottom] = [left + x, top + y, right - x, bottom - y];
		let mut histograms = vec![[0usize; 4]; 1 << 16];
		for row in top..bottom {
			let line = &self.pixels[3 * row * self.width..][3 * left..3 * right];
			for pixel in line.chunks_exact(3) {
				let samples = [pixel[0], pixel[1], pixel[2], luminance(pixel)];
				for (c, v) in samples.into_iter().enumerate() {
					histograms[usize::from(v)][c] += 1;
				}
			}
		}
		let clip = ((right - left) * (bottom - top)) as f64 * CLIP;
		let [red, green, blue, gray] = std::array::from_fn(|c| {
			// The first value at which more than `clip` samples are passed
			let end = |values: &mut dyn Iterator<Item = usize>| {
				let mut sum = 0;
				for v in values {
					sum += histograms[v][c];
					if sum as f64 > clip {
						return v as u16;
					}
				}
				0
			};
			[end(&mut (0..1 << 16)), end(&mut (0..1 << 16).rev())]
		});
		let [r, g, b] = negative_levels([red, green, blue], self.base);
		// A slide's own colours are right, so its channels share one white
		let slide = [
			red[0].min(green[0]).min(blue[0]),
			red[1].max(green[1]).max(blue[1]),
		];
		[r, g, b, gray, slide, slide, slide]
	}
}

/// The samples of a colour negative shown as white and black, from the darkest and brightest of
/// each channel. Black is counted from the film `base`, and all channels share one density range, so
/// a scene of mostly one colour keeps it. Without a trusted base, each channel's brightest sample
/// stands in for it.
fn negative_levels(ends: [[u16; 2]; 3], base: Option<[u16; 3]>) -> [[u16; 2]; 3] {
	let ends = ends.map(|channel| channel.map(|v| f64::from(v.max(1))));
	let brightest = ends.map(|[_, high]| high);
	let base = base
		.map(|base| base.map(f64::from))
		.filter(|base| (0..3).all(|c| brightest[c] <= BASE_TOLERANCE * base[c]))
		.unwrap_or(brightest);
	let density = |c: usize, end: usize| GAINS[c] * (base[c] / ends[c][end]).log10();
	let black = (0..3)
		.map(|c| density(c, 1))
		.fold(f64::MAX, f64::min)
		.clamp(0.0, MAX_BLACK);
	let white = (0..3)
		.map(|c| density(c, 0))
		.fold(f64::MIN, f64::max)
		.clamp(black + RANGE.0, black + RANGE.1);
	std::array::from_fn(|c| {
		[white, black].map(|d| (base[c] * 10f64.powf(-d / GAINS[c])).round().max(1.0) as u16)
	})
}

/// The brightness of an RGB pixel, as in src/lib/film.ts.
fn luminance(pixel: &[u16]) -> u16 {
	let [r, g, b] = [pixel[0], pixel[1], pixel[2]].map(f64::from);
	(0.299 * r + 0.587 * g + 0.114 * b) as u16
}

/// What scans of the previewed strip need.
struct Strip {
	/// The strip address of each thumbnail column.
	columns: Vec<u32>,
	perforations: PerfInformation,
	base_density: Option<[f64; 3]>,
	preview_film: Film,
	/// Which thumbnail columns show bare light instead of film.
	light: Vec<bool>,
	/// What was last measured on a gap and the film, resolution, use of infrared and thumbnail
	/// column it is for.
	metered: Option<((Film, u16, bool, usize), Metered)>,
}

/// What the gap between frames tells about scanning a negative.
#[derive(Clone)]
struct Metered {
	exposures: Exposures,
	/// The film base at these exposures, unless it couldn't be read.
	base: Option<[u16; 3]>,
}

async fn open(session: &mut Option<Session>) -> Result<&mut Session, Error> {
	if session.is_none() {
		let devices = device::list().await;
		let device = devices.first().ok_or(Error::NotFound)?;
		*session = Some(Session::open(device.open().await?).await?);
	}
	session.as_mut().ok_or(Error::NotFound)
}

/// Whether film is in the adapter. The SA-21 reports ready even when empty; a medium change seen
/// by `media_loaded` refreshes the capabilities, whose frame count is 0 without film.
async fn loaded(session: &mut Session) -> Result<bool, Error> {
	session.media_loaded().await?;
	Ok(session.capabilities().address.loaded_frames > 0)
}

enum Failure {
	Scanner(Error),
	Other(String),
}

impl From<Error> for Failure {
	fn from(e: Error) -> Self {
		Self::Scanner(e)
	}
}

impl From<&str> for Failure {
	fn from(e: &str) -> Self {
		Self::Other(e.into())
	}
}

/// Runs a blocking scanner operation, waiting for the running one. Drops the session if the scanner stopped
/// answering, so the next operation reconnects.
async fn run<T: Send + 'static>(
	app: AppHandle,
	op: impl AsyncFnOnce(&mut Connection) -> Result<T, Failure> + Send + 'static,
) -> Result<T, String> {
	tauri::async_runtime::spawn_blocking(move || {
		let scanner = app.state::<Scanner>();
		let mut state = scanner.0.lock().map_err(|_| "Scanner state is broken")?;
		match pollster::block_on(op(&mut state)) {
			Ok(value) => Ok(value),
			Err(Failure::Scanner(Error::Media(Intervention::FilmOutOfStandard))) => Err(
				"The scanner didn't recognise the film. Take the strip out and insert it again, straight and with the shiny side up."
					.into(),
			),
			Err(Failure::Scanner(e)) => {
				if matches!(e, Error::Transport(_) | Error::NotFound) {
					state.session = None;
					state.strip = None;
				}
				Err(e.to_string())
			}
			Err(Failure::Other(e)) => Err(e),
		}
	})
	.await
	.map_err(|e| e.to_string())?
}

/// Indices of the red, green and blue planes in a pass's samples.
fn rgb_planes(pass: &Pass) -> Result<[usize; 3], Failure> {
	let find = |band| pass.layout.colors().position(|id| Band::from(id) == band);
	match (find(Band::Red), find(Band::Green), find(Band::Blue)) {
		(Some(r), Some(g), Some(b)) => Ok([r, g, b]),
		_ => Err("The scan has no RGB channels".into()),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn levels_ignore_hot_pixels() {
		let mut pixels: Vec<u16> = (0..100 * 100)
			.flat_map(|i| [if i % 2 == 0 { 1000 } else { 2000 }; 3])
			.collect();
		for (i, v) in [(5050, 0), (5151, u16::MAX)] {
			pixels[3 * i..][..3].fill(v);
		}
		// The outermost 2% are left out too
		pixels[..3 * 200].fill(60000);
		let scan = Scan {
			width: 100,
			height: 100,
			resolution: 4000,
			pixels,
			base: None,
			make: String::new(),
			model: String::new(),
			time: String::new(),
		};
		let whole = Crop {
			left: 0.0,
			top: 0.0,
			right: 1.0,
			bottom: 1.0,
		};
		let levels = scan.levels(&whole);
		assert_eq!(levels[4..], [[1000, 2000]; 3]);
		// Luminance rounds down
		assert!(levels[3][0].abs_diff(1000) <= 1 && levels[3][1].abs_diff(2000) <= 1);
	}

	#[test]
	fn negative_levels_keep_a_dominant_colour() {
		let base: [u16; 3] = [60000, 50000, 40000];
		// Samples of the base seen through these densities
		let ends = |white: [f64; 3]| {
			std::array::from_fn(|c| {
				let low = f64::from(base[c]) * 10f64.powf(-white[c] / GAINS[c]);
				[low.round() as u16, base[c]]
			})
		};
		let neutral = negative_levels(ends([1.5; 3]), Some(base));
		// Red flowers: only red is dense, and the channels must not be evened out
		let red = negative_levels(ends([1.5, 0.7, 0.7]), Some(base));
		for c in 0..3 {
			assert_eq!(neutral[c][1], base[c]);
			assert!(neutral[c][0].abs_diff(red[c][0]) <= 1);
			assert_eq!(neutral[c][1], red[c][1]);
		}
	}

	#[test]
	fn negative_levels_distrust_a_base_darker_than_the_scan() {
		let ends = [[1000, 60000], [1000, 50000], [1000, 40000]];
		assert_eq!(
			negative_levels(ends, Some([30000; 3])),
			negative_levels(ends, None)
		);
	}
}
