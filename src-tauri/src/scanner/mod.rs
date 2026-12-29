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

/// The open session, strip preview and current page calibration, kept between commands.
#[derive(Default)]
struct Connection {
	session: Option<Session>,
	strip: Option<Strip>,
	calibration: Option<(CalibrationKey, Exposures)>,
}

#[derive(Clone, PartialEq, Eq)]
struct CalibrationKey {
	prefix: String,
	page: u32,
	stock: String,
	film: Film,
	resolution: u16,
	clean: bool,
	custom: Option<(u64, u64, u64, u64)>,
}

#[derive(Clone, Copy, Deserialize)]
pub struct CalibrationRect {
	left: f64,
	top: f64,
	right: f64,
	bottom: f64,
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
	/// The scanner's vendor and product names.
	make: String,
	model: String,
	/// When it was scanned, as a TIFF DateTime.
	time: String,
}

/// The share of samples left out at each end of the levels, as `CLIP` in src/lib/film.ts.
const CLIP: f64 = 0.001;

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

	/// The darkest and brightest samples of red, green, blue and [`luminance`] within `crop`,
	/// leaving out [`CLIP`] of them at each end and the crop's outermost 2% on each side.
	fn levels(&self, crop: &Crop) -> [[u16; 2]; 4] {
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
		std::array::from_fn(|c| {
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
		})
	}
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
	calibration_gap: Option<nkscan::protocol::data::Rect>,
	calibration_range: (u32, u32),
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
					state.calibration = None;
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
		assert_eq!(levels[..3], [[1000, 2000]; 3]);
		// Luminance rounds down
		assert!(levels[3][0].abs_diff(1000) <= 1 && levels[3][1].abs_diff(2000) <= 1);
	}
}
