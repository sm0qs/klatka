use std::ops::ControlFlow;

use nkscan::protocol::data::Rect;
use nkscan::protocol::decode::Samples;
use nkscan::scan::framing;
use nkscan::scan::profile::Film;

use super::edges::{self, PHOTO_LENGTH};
use super::{Connection, Failure, SCANS, Strip, loaded, luminance, open, rgb_planes};

/// From a detected frame's top, which lies at the end of the photo before it, to the middle of
/// the gap between the photos, in 4000-dpi pel.
const GAP_OFFSET: u32 = 180;
/// How far from where a frame's photo is expected its edges are searched, in millimetres.
const SEARCH: f64 = 3.0;

/// Runs frame discovery on the loaded strip and answers its thumbnail with a scan window for
/// each frame found, little-endian: width, height, window length in columns and window count (u32),
/// each window's first column (u32), the calibration-area presence flag and four preview shares,
/// then raw 16-bit RGB pixels row by row, the strip running left to right.
pub async fn preview(state: &mut Connection, film: Film) -> Result<Vec<u8>, Failure> {
	state.strip = None;
	SCANS.lock().unwrap().clear();
	let session = open(&mut state.session).await?;
	session.refresh().await?;
	if !loaded(session).await? {
		return Err("No film loaded".into());
	}
	session.stage().await?;

	let mut samples = Samples::default();
	let discovery = framing::discover_with(session, None, film, &mut samples, |_| {
		ControlFlow::Continue(())
	})
	.await?;
	let (Some(pass), Some(columns)) = (&discovery.thumbnail, discovery.column_addresses) else {
		return Err("The scanner gave no thumbnail mapped to strip addresses".into());
	};
	// The next pass may replace the readings
	let perforations = session.read_perforations().await?;
	samples.to_full_scale(pass.layout.sample_bits());
	let image = pass.image(&samples)?;
	let planes = rgb_planes(pass)?;

	let calibration_gap = find_calibration_gap(&discovery.frames);
	let x_axis = &session.capabilities().address.x_axis;
	let calibration_range = (x_axis.address_range.start, x_axis.address_range.start + x_axis.boundary);
	let calibration_shares = calibration_gap
		.and_then(|gap| preview_calibration(gap, &columns, calibration_range));
	let boundary = session.capabilities().address.y_axis.boundary;
	let column = |y: u32| columns.partition_point(|&c| c < y);
	let tops = discovery.frames.iter().map(|f| f.top + GAP_OFFSET);
	let length = tops
		.clone()
		.next()
		.map_or(0, |top| column(top + boundary) - column(top));
	let priors: Vec<usize> = tops.map(column).collect();
	// The boundary, like every address, counts dots at the optical resolution
	let optical = f64::from(session.capabilities().address.y_axis.optical_dpi);
	let photo = length as f64 * (PHOTO_LENGTH / 25.4 * optical) / f64::from(boundary);
	let (profile, _) = edges::profiles(image.cols, image.rows, |col, row| {
		let at = row * image.stride + col;
		luminance(&planes.map(|p| image.colors[p][at]))
	});
	let mut starts = place(&profile, &priors, length, photo);
	// Push overlapping windows apart, then back from the end of the strip
	for i in 1..starts.len() {
		starts[i] = starts[i].max(starts[i - 1] + length);
	}
	let mut end = image.cols;
	for start in starts.iter_mut().rev() {
		*start = (*start).min(end.saturating_sub(length));
		end = *start;
	}

	let mut out = Vec::with_capacity(16 + starts.len() * 4 + image.rows * image.cols * 6);
	let header = [image.cols, image.rows, length, starts.len()];
	for value in header.into_iter().chain(starts) {
		out.extend_from_slice(&(value as u32).to_le_bytes());
	}
	out.extend_from_slice(&(if calibration_shares.is_some() { 1u32 } else { 0 }).to_le_bytes());
	for share in calibration_shares.unwrap_or([0.0; 4]) {
		out.extend_from_slice(&share.to_le_bytes());
	}
	for row in 0..image.rows {
		for col in 0..image.cols {
			for p in planes {
				out.extend_from_slice(&image.colors[p][row * image.stride + col].to_le_bytes());
			}
		}
	}
	state.strip = Some(Strip {
		columns,
		perforations,
		base_density: discovery.base_density,
		preview_film: film,
		calibration_gap,
		calibration_range,
	});
	Ok(out)
}

/// Projects the detected scanner-area rectangle into shares of the strip preview.
fn preview_calibration(
	gap: Rect,
	columns: &[u32],
	(x_start, x_end): (u32, u32),
) -> Option<[f32; 4]> {
	if columns.len() < 2 || x_start >= x_end {
		return None;
	}
	let column = |address: u32| {
		(columns.partition_point(|&value| value < address) as f64 / columns.len() as f64)
			.clamp(0.0, 1.0) as f32
	};
	let row = |address: u32| {
		((address.saturating_sub(x_start)) as f64 / (x_end - x_start) as f64).clamp(0.0, 1.0)
			as f32
	};
	let shares = [column(gap.top), row(gap.left), column(gap.bottom), row(gap.right)];
	(shares[0] < shares[2] && shares[1] < shares[3]).then_some(shares)
}

/// The middle half of the widest inter-frame gap, where no photographed scene lies.
fn find_calibration_gap(frames: &[Rect]) -> Option<Rect> {
	let mut frames = frames.to_vec();
	frames.sort_by_key(|frame| frame.top);
	frames
		.windows(2)
		.filter_map(|pair| {
			let (top, bottom) = (pair[0].bottom, pair[1].top);
			let (left, right) = (pair[0].left.max(pair[1].left), pair[0].right.min(pair[1].right));
			let gap = bottom.checked_sub(top)?;
			let inset = gap / 4;
			let (top, bottom) = (top + inset, bottom - inset);
			(top < bottom && left < right).then_some(Rect {
				top,
				left,
				bottom,
				right,
			})
		})
		.max_by_key(|gap| gap.bottom - gap.top)
}

/// Where the windows of `length` columns go: each is centred on the photo of `photo` columns found
/// in the thumbnail's column `profile` near where `priors` put it. A frame whose photo has no clear
/// edges is moved like the median of the others.
fn place(profile: &[f64], priors: &[usize], length: usize, photo: f64) -> Vec<usize> {
	let margin = (length as f64 - photo) / 2.0;
	let search = photo * SEARCH / PHOTO_LENGTH;
	let shifts: Vec<Option<f64>> = priors
		.iter()
		.map(|&prior| {
			let expected = prior as f64 + margin;
			let from = (expected - search).max(0.0) as usize;
			let to = (expected + photo + search).max(0.0) as usize + 1;
			let (start, _) = edges::find(profile, photo, from..to)?;
			Some(start as f64 - expected)
		})
		.collect();
	let mut confident: Vec<f64> = shifts.iter().flatten().copied().collect();
	confident.sort_by(f64::total_cmp);
	let middle = confident.len() / 2;
	let median = match confident.len() {
		0 => 0.0,
		n if n % 2 == 0 => (confident[middle - 1] + confident[middle]) / 2.0,
		_ => confident[middle],
	};
	priors
		.iter()
		.zip(shifts)
		.map(|(&prior, shift)| (prior as f64 + shift.unwrap_or(median)).round().max(0.0) as usize)
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn finds_the_middle_of_the_widest_inter_frame_gap() {
		let frames = [
			Rect {
				top: 300,
				left: 10,
				bottom: 400,
				right: 90,
			},
			Rect {
				top: 0,
				left: 0,
				bottom: 100,
				right: 100,
			},
			Rect {
				top: 120,
				left: 5,
				bottom: 220,
				right: 95,
			},
		];
		assert_eq!(
			find_calibration_gap(&frames),
			Some(Rect {
				top: 240,
				left: 10,
				bottom: 280,
				right: 90,
			})
		);
	}

	#[test]
	fn centres_windows_on_photos() {
		// Windows of 145 columns around photos of 137, which lie 6 columns after the priors say
		let priors = [10, 160, 310];
		let profile: Vec<f64> = (0..480)
			.map(|i| {
				// The last photo is blank, so only the others have edges
				let photo = [20, 170]
					.iter()
					.any(|&from| (from..from + 137).contains(&i));
				if photo { 9.0 } else { 10.5 }
			})
			.collect();
		assert_eq!(place(&profile, &priors, 145, 137.0), [16, 166, 316]);
		assert_eq!(place(&[10.0; 480], &priors, 145, 137.0), priors);
	}
}
