//! Finding where a photo starts and ends along one axis of a scan.

use std::ops::Range;

/// The length of a 35 mm photo along the strip, in millimetres.
pub const PHOTO_LENGTH: f64 = 36.0;
/// The height of a 35 mm photo across the strip, in millimetres.
pub const PHOTO_HEIGHT: f64 = 24.0;

/// The smallest step of mean ln(luma) taken for an edge: about a sixth in brightness.
const MIN_STEP: f64 = 0.15;

/// The mean ln(luma) of every column and every row of a `width` by `height` picture, each over the
/// central 80% of the other direction.
pub fn profiles(
	width: usize,
	height: usize,
	luma: impl Fn(usize, usize) -> u16,
) -> (Vec<f64>, Vec<f64>) {
	let central = |size: usize| size / 10..size - size / 10;
	let (across, down) = (central(width), central(height));
	let mut columns = vec![0.0; width];
	let mut rows = vec![0.0; height];
	for (y, row) in rows.iter_mut().enumerate() {
		let in_down = down.contains(&y);
		for (x, column) in columns.iter_mut().enumerate() {
			let in_across = across.contains(&x);
			if !in_down && !in_across {
				continue;
			}
			let value = f64::from(luma(x, y).max(1)).ln();
			if in_down {
				*column += value;
			}
			if in_across {
				*row += value;
			}
		}
	}
	columns.iter_mut().for_each(|v| *v /= down.len() as f64);
	rows.iter_mut().for_each(|v| *v /= across.len() as f64);
	(columns, rows)
}

/// The start and end of a photo about `expected` lines long, both within `within`: the pair of
/// boundaries between lines of `profile`, 97% to 102% of `expected` apart, with the largest steps in
/// brightness, either way. `None` when either step is too weak to trust.
pub fn find(profile: &[f64], expected: f64, within: Range<usize>) -> Option<(usize, usize)> {
	// How many lines on each side of a boundary are compared, to get over a blurred edge
	let reach = (expected / 500.0).round().max(2.0) as usize;
	let mut sums = vec![0.0];
	for value in profile {
		sums.push(sums[sums.len() - 1] + value);
	}
	let mean = |from: usize, to: usize| (sums[to] - sums[from]) / (to - from) as f64;
	let steps: Vec<f64> = (0..profile.len())
		.map(|i| {
			if i == 0 {
				return 0.0;
			}
			let after = mean(i, (i + reach).min(profile.len()));
			(after - mean(i.saturating_sub(reach), i)).abs()
		})
		.collect();
	let shortest = (0.97 * expected).floor() as usize;
	let longest = (1.02 * expected).ceil() as usize;
	let last = within.end.min(profile.len());
	let mut best: Option<(usize, usize)> = None;
	for start in within.start..last {
		for end in start + shortest..(start + longest + 1).min(last) {
			if best.is_none_or(|(a, b)| steps[start] + steps[end] > steps[a] + steps[b]) {
				best = Some((start, end));
			}
		}
	}
	best.filter(|&(start, end)| steps[start].min(steps[end]) >= MIN_STEP)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A profile of `len` lines at `around` brightness with a photo at `photo` from `from` to `to`.
	fn profile(len: usize, from: usize, to: usize, around: f64, photo: f64) -> Vec<f64> {
		(0..len)
			.map(|i| {
				// Some picture content, much weaker than the photo's edges
				let content = if i % 20 < 10 { 0.0 } else { 0.05 };
				if (from..to).contains(&i) {
					(photo).ln() + content
				} else {
					around.ln()
				}
			})
			.collect()
	}

	#[test]
	fn finds_negative_photo_in_light_base() {
		let negative = profile(200, 23, 160, 40000.0, 12000.0);
		assert_eq!(find(&negative, 137.0, 0..200), Some((23, 160)));
	}

	#[test]
	fn finds_slide_photo_in_dark_surround() {
		let slide = profile(6000, 120, 5790, 300.0, 20000.0);
		assert_eq!(find(&slide, 5669.0, 0..6000), Some((120, 5790)));
	}

	#[test]
	fn distrusts_weak_edges() {
		// A night shot on negative film: the photo is hardly denser than the base
		let night = profile(200, 23, 160, 40000.0, 38000.0);
		assert_eq!(find(&night, 137.0, 0..200), None);
		// Only one edge lies within the searched range
		let negative = profile(200, 23, 160, 40000.0, 12000.0);
		assert_eq!(find(&negative, 137.0, 0..150), None);
	}
}
