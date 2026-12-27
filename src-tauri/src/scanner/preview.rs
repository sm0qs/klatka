use std::ops::ControlFlow;

use nkscan::protocol::decode::Samples;
use nkscan::scan::framing;
use nkscan::scan::profile::Film;

use super::{Connection, Failure, SCANS, Strip, loaded, open, rgb_planes};

/// From a detected frame's top, which lies at the end of the photo before it, to the middle of
/// the gap between the photos, in 4000-dpi pel.
const GAP_OFFSET: u32 = 180;

/// Runs frame discovery on the loaded strip and answers its thumbnail with a scan window for
/// each frame found, little-endian: width, height, window length in columns and window count (u32),
/// each window's first column (u32), then raw 16-bit RGB pixels row by row, the strip running left
/// to right.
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

	let boundary = session.capabilities().address.y_axis.boundary;
	let column = |y: u32| columns.partition_point(|&c| c < y);
	let tops = discovery.frames.iter().map(|f| f.top + GAP_OFFSET);
	let length = tops
		.clone()
		.next()
		.map_or(0, |top| column(top + boundary) - column(top));
	let mut starts: Vec<usize> = tops.map(column).collect();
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
		exposures: None,
	});
	Ok(out)
}
