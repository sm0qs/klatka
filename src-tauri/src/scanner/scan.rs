use std::ops::ControlFlow;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use nkscan::protocol::data::{BoundaryType2, Rect};
use nkscan::protocol::decode::Samples;
use nkscan::scan::boundary::perforation::record_at;
use nkscan::scan::clean::clean_frame;
use nkscan::scan::focus::{Focus, Focused};
use nkscan::scan::meter::{Area, Metering};
use nkscan::scan::pass::Pass;
use nkscan::scan::profile::Film;
use nkscan::scan::window::Recipe;
use serde::Serialize;
use tauri::ipc::{Channel, InvokeResponseBody};

use super::edges::{self, PHOTO_HEIGHT, PHOTO_LENGTH};
use super::{
	CalibrationKey, CalibrationRect, Connection, Crop, Failure, SCANS, Scan, Strip, loaded,
	luminance, open, rgb_planes,
};

/// Long enough for a full-resolution pass over the largest window, as nkscan allows.
const SCAN_TIMEOUT: Duration = Duration::from_secs(1800);
/// The most pixels on the long edge of a scan's picture.
const PICTURE_EDGE: usize = 1600;
/// How much of a photo's size a suggested crop cuts off each side, so no border remains.
const CROP_INSET: f64 = 0.003;

/// Whether the running scan is to stop. Checked while image data is read, as the film must not be
/// stopped mid-move.
pub static CANCELLED: AtomicBool = AtomicBool::new(false);

/// What the scanner is doing.
#[derive(Clone, Serialize)]
pub struct Progress {
	/// The number of the window, from 0.
	frame: usize,
	step: &'static str,
	/// How much of the frame's scan was read.
	percent: u64,
}

fn checkpoint() -> ControlFlow<()> {
	if CANCELLED.load(Ordering::Relaxed) {
		ControlFlow::Break(())
	} else {
		ControlFlow::Continue(())
	}
}

/// Converts preview shares to scanner coordinates; an empty or invalid selection uses auto-detection.
fn custom_calibration(calibration: Option<CalibrationRect>, strip: &Strip) -> Option<Rect> {
	let CalibrationRect {
		left,
		top,
		right,
		bottom,
	} = calibration?;
	if ![left, top, right, bottom]
		.into_iter()
		.all(|share| share.is_finite() && (0.0..=1.0).contains(&share))
		|| left >= right
		|| top >= bottom
	{
		return None;
	}
	let columns = &strip.columns;
	if columns.len() < 2 {
		return None;
	}
	let address_at = |share: f64| {
		let pos = (share * columns.len() as f64).min((columns.len() - 1) as f64);
		let from = pos.floor() as usize;
		let to = pos.ceil() as usize;
		(columns[from] as f64 + (columns[to] as f64 - columns[from] as f64) * (pos - from as f64))
			.round() as u32
	};
	let (x_start, x_end) = strip.calibration_range;
	let x_address = |share: f64| {
		(x_start as f64 + (x_end - x_start) as f64 * share).round() as u32
	};
	let rect = Rect {
		top: address_at(left),
		left: x_address(top),
		bottom: address_at(right),
		right: x_address(bottom),
	};
	(rect.top < rect.bottom && rect.left < rect.right).then_some(rect)
}

/// Scans the full-size windows numbered `frames` (from 0) of `film` at `resolution` dpi, keeping
/// the scans in [`SCANS`] and sending each one's [`picture`] through `on_scanned`. Answers
/// warnings.
///
/// The unit moves the film by the frame table entry a window starts at, so the table is first
/// replaced with one entry for each of `starts`, increasing thumbnail columns. That includes the
/// windows not scanned, as the unit misplaces the film when the number of entries changes.
///
/// Capture exposures are metered once from an inter-frame gap (or a valid custom calibration area),
/// then reused for each window. A valid album page keeps that calibration for later strips. Focus
/// points in `focus` are shares of the picture's width and height.
///
/// With `clean`, infrared is scanned too and dust and scratches it shows are removed.
pub async fn scan(
	state: &mut Connection,
	starts: &[usize],
	frames: &[usize],
	focus: &[(f32, f32)],
	calibration: Option<CalibrationRect>,
	film: Film,
	resolution: u16,
	clean: bool,
	album_prefix: String,
	page: Option<u32>,
	film_stock: String,
	on_scanned: &Channel<InvokeResponseBody>,
	on_progress: &Channel<Progress>,
) -> Result<Vec<String>, Failure> {
	if frames.is_empty() {
		return Ok(Vec::new());
	}
	let session = open(&mut state.session).await?;
	if !loaded(session).await? {
		return Err("No film loaded".into());
	}
	let strip = state.strip.as_ref().ok_or(
		"The strip has no preview. Save your scans, then eject the strip and insert it again.",
	)?;
	let recipe = Recipe::new(session.capabilities(), Some(resolution), 1, false, clean);
	recipe.supported(session.capabilities())?;

	let address = &session.capabilities().address;
	let (x, y) = (&address.x_axis, &address.y_axis);
	let (left, right) = (x.address_range.start, x.address_range.start + x.boundary);
	let (length, optical) = (y.boundary, y.optical_dpi);
	let end = strip.columns.last().copied().unwrap_or(0);

	let entries = starts
		.iter()
		.map(|&start| record_at(&strip.perforations, optical, *strip.columns.get(start)?))
		.collect::<Option<Vec<_>>>()
		.ok_or("A scan area lies outside the strip")?;
	if !entries.is_sorted_by(|a, b| a.top < b.top) {
		return Err("Two scan areas start at the same place".into());
	}
	let table = BoundaryType2 { frames: entries };
	session.set_boundaries_type2(&table).await?;

	let custom = custom_calibration(calibration, strip);
	let prefix = album_prefix.trim();
	let calibration_key = match page {
		Some(page)
			if page <= 999
				&& !prefix.is_empty()
				&& !prefix.contains('/')
				&& !prefix.starts_with('.') =>
		{
			Some(CalibrationKey {
				prefix: prefix.to_owned(),
				page,
				stock: film_stock.trim().to_owned(),
				film,
				resolution,
				clean,
				custom: custom.and(calibration).map(|rect| {
					(
						rect.left.to_bits(),
						rect.top.to_bits(),
						rect.right.to_bits(),
						rect.bottom.to_bits(),
					)
				}),
			})
		}
		_ => None,
	};
	let cached = calibration_key.as_ref().and_then(|key| {
		state
			.calibration
			.as_ref()
			.filter(|(cached, _)| cached == key)
			.map(|(_, exposures)| exposures.clone())
	});
	let exposures = if let Some(cached) = cached {
		cached
	} else {
		state.calibration = None;
		let gap = custom.or(strip.calibration_gap).ok_or(
			"No inter-frame gap was found for exposure calibration; no frame was scanned",
		)?;
		let mut metering = Metering {
			base_density: (strip.preview_film == film)
				.then_some(strip.base_density)
				.flatten(),
			..Metering::new(film)
		};
		metering.area = Area::Custom {
			top: 0.0,
			left: 0.0,
			bottom: 1.0,
			right: 1.0,
		};
		let _ = on_progress.send(Progress {
			frame: frames[0],
			step: "metering",
			percent: 0,
		});
		let exposures = session
			.autoexpose_frame_with(gap, &recipe, &metering, |_, _| checkpoint())
			.await?;
		if let Some(key) = calibration_key {
			state.calibration = Some((key, exposures.clone()));
		}
		exposures
	};
	let identity = &session.capabilities().identity;
	let make = identity.vendor.trim().to_owned();
	let model = identity.product.trim().to_owned();
	let mut samples = Samples::default();
	let mut warnings = Vec::new();
	for (&i, &(across, down)) in frames.iter().zip(focus) {
		let entry = table.frames.get(i).ok_or("No such frame")?;
		let area = Rect {
			top: entry.top,
			left,
			bottom: (entry.top + length).min(end),
			right,
		};
		let report = |step, percent| {
			let _ = on_progress.send(Progress {
				frame: i,
				step,
				percent,
			});
		};
		report("focusing", 0);
		// The picture's bottom row is the first pixel of the sensor
		let point = Focus::Auto {
			at: (1.0 - down, across),
			color: None,
		};
		if session.focus_frame(area, point).await? == Focused::NotReached {
			warnings.push(format!("Frame {}: autofocus did not converge", i + 1));
		}
		let mut windows = recipe.windows(session.capabilities(), area)?;
		exposures.apply(&mut windows);
		report("scanning", 0);
		let mut reported = 0;
		let pass = session
			.scan_pass_with(&windows, SCAN_TIMEOUT, &mut samples, |read| {
				let percent = (100 * read.bytes / read.total.max(1)).min(100);
				if percent > reported {
					reported = percent;
					report("scanning", percent);
				}
				checkpoint()
			})
			.await?;
		if pass.blocks == 0 {
			return Err(Failure::Other(format!(
				"The scanner gave nothing for frame {}",
				i + 1
			)));
		}
		if !pass.complete {
			warnings.push(format!(
				"Frame {}: the scan came back incomplete and was discarded; scan it again",
				i + 1
			));
			continue;
		}
		samples.to_full_scale(pass.layout.sample_bits());
		if clean {
			report("removing dust", 100);
			let model = session.capabilities().identity.model();
			if let Err(e) = clean_frame(&mut samples, &pass, model, film) {
				warnings.push(format!("Frame {}: dust not removed: {e}", i + 1));
			}
		}
		let scan = Scan {
			make: make.clone(),
			model: model.clone(),
			time: now(),
			..full(&pass, &samples, resolution)?
		};
		let picture = picture(i, &scan, &suggest_crop(&scan));
		SCANS.lock().unwrap().insert(i, Arc::new(scan));
		let _ = on_scanned.send(InvokeResponseBody::Raw(picture));
	}
	Ok(warnings)
}

fn full(pass: &Pass, samples: &Samples, resolution: u16) -> Result<Scan, Failure> {
	let image = pass.image(samples)?;
	let planes = rgb_planes(pass)?;
	let mut pixels = Vec::with_capacity(image.cols * image.rows * 3);
	for row in 0..image.rows {
		let [r, g, b] = planes.map(|p| &image.colors[p][row * image.stride..][..image.cols]);
		for ((&r, &g), &b) in r.iter().zip(g).zip(b) {
			pixels.extend_from_slice(&[r, g, b]);
		}
	}
	Ok(Scan {
		width: image.cols,
		height: image.rows,
		resolution,
		pixels,
		make: String::new(),
		model: String::new(),
		time: String::new(),
	})
}

/// The local time now, as a TIFF DateTime.
fn now() -> String {
	// SAFETY: a zeroed `tm` is valid, and both pointers are to live locals
	let tm = unsafe {
		let time = libc::time(std::ptr::null_mut());
		let mut tm: libc::tm = std::mem::zeroed();
		libc::localtime_r(&time, &mut tm);
		tm
	};
	format!(
		"{:04}:{:02}:{:02} {:02}:{:02}:{:02}",
		tm.tm_year + 1900,
		tm.tm_mon + 1,
		tm.tm_mday,
		tm.tm_hour,
		tm.tm_min,
		tm.tm_sec
	)
}

/// The crop around the photo in `scan`, whose width runs along the strip. An axis without clear
/// edges gets a photo's size in the middle.
// shortcut: only full 35 mm frames; half-frame and panoramic cameras need their own photo sizes
fn suggest_crop(scan: &Scan) -> Crop {
	let (columns, rows) = edges::profiles(scan.width, scan.height, |x, y| {
		luminance(&scan.pixels[3 * (y * scan.width + x)..][..3])
	});
	let [(left, right), (top, bottom)] =
		[(columns, PHOTO_LENGTH), (rows, PHOTO_HEIGHT)].map(|(profile, millimetres)| {
			let size = profile.len() as f64;
			let photo = millimetres / 25.4 * f64::from(scan.resolution);
			let (start, end) = match edges::find(&profile, photo, 0..profile.len()) {
				Some((start, end)) => (start as f64, end as f64),
				None => ((size - photo) / 2.0, (size + photo) / 2.0),
			};
			let inset = CROP_INSET * photo;
			(
				((start + inset) / size).max(0.0),
				((end - inset) / size).min(1.0),
			)
		});
	Crop {
		left,
		top,
		right,
		bottom,
	}
}

/// The scan of window `frame` averaged down to at most [`PICTURE_EDGE`]: little-endian window
/// number, width and height (u32), the suggested crop's left, top, right and bottom (f32), then raw
/// 16-bit RGB pixels row by row, the strip running left to right.
fn picture(frame: usize, scan: &Scan, crop: &Crop) -> Vec<u8> {
	let k = scan.width.max(scan.height).div_ceil(PICTURE_EDGE).max(1);
	let (width, height) = (scan.width / k, scan.height / k);
	let mut out = Vec::with_capacity(28 + width * height * 6);
	for value in [frame, width, height] {
		out.extend_from_slice(&(value as u32).to_le_bytes());
	}
	for share in [crop.left, crop.top, crop.right, crop.bottom] {
		out.extend_from_slice(&(share as f32).to_le_bytes());
	}
	for row in 0..height {
		for col in 0..width {
			let mut sums = [0u64; 3];
			for y in row * k..(row + 1) * k {
				let block = &scan.pixels[3 * (y * scan.width + col * k)..][..3 * k];
				for pixel in block.chunks_exact(3) {
					for (sum, &v) in sums.iter_mut().zip(pixel) {
						*sum += u64::from(v);
					}
				}
			}
			for sum in sums {
				out.extend_from_slice(&((sum / (k * k) as u64) as u16).to_le_bytes());
			}
		}
	}
	out
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn suggests_crop_around_photo() {
		// At 100 dpi a photo is about 142 by 94 pixels; here it lies off centre along the strip,
		// and fills the whole height
		let (width, height) = (150, 94);
		let pixels = (0..width * height)
			.flat_map(|i| {
				let photo = (6..147).contains(&(i % width));
				[if photo { 10000 } else { 40000 }; 3]
			})
			.collect();
		let scan = Scan {
			width,
			height,
			resolution: 100,
			pixels,
			make: String::new(),
			model: String::new(),
			time: String::new(),
		};
		let crop = suggest_crop(&scan);
		let close = |share: f64, pixel: f64, size: usize| (share * size as f64 - pixel).abs() < 1.0;
		assert!(close(crop.left, 6.0, width) && close(crop.right, 147.0, width));
		assert!(close(crop.top, 0.0, height) && close(crop.bottom, 94.0, height));
	}
}
