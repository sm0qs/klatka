pub mod commands;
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

/// The last scan of each window, by its number (from 0); dropped once the strip is out. Kept apart
/// from the [`Connection`], so scans can be saved while the scanner works.
static SCANS: Mutex<BTreeMap<usize, Arc<Scan>>> = Mutex::new(BTreeMap::new());

/// A scan at full resolution: raw 16-bit RGB pixels row by row, the strip running left to right.
struct Scan {
	width: usize,
	height: usize,
	/// In dpi.
	resolution: u16,
	pixels: Vec<u16>,
}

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

	/// The lowest and highest sample of red, green, blue and [`luminance`] within `crop`.
	fn levels(&self, crop: &Crop) -> [[u16; 2]; 4] {
		let [left, top, right, bottom] = self.edges(crop);
		let mut levels = [[u16::MAX, 0]; 4];
		for row in top..bottom {
			let line = &self.pixels[3 * row * self.width..][3 * left..3 * right];
			for pixel in line.chunks_exact(3) {
				let samples = [pixel[0], pixel[1], pixel[2], luminance(pixel)];
				for (level, v) in levels.iter_mut().zip(samples) {
					*level = [level[0].min(v), level[1].max(v)];
				}
			}
		}
		levels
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
	/// The last metered exposures and the film, resolution and use of infrared they are for.
	exposures: Option<((Film, u16, bool), Exposures)>,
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
				if matches!(e, Error::Transport(_)) {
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
