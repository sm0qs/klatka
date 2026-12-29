use std::fs;
use std::sync::atomic::Ordering;
use std::thread;

use nkscan::error::Error;
use nkscan::protocol::sense::Intervention;
use nkscan::scan::profile::Film;
use serde::Serialize;
use tauri::ipc::{Channel, InvokeResponseBody, Response};
use tauri::{AppHandle, Manager};

use super::{
	CalibrationRect, Crop, SCANS, loaded, open, preview as previewing, run, save as saving,
	scan as scanning,
};

/// How many frames are saved at once, as each needs a second copy of its scan in memory.
const SAVED_AT_ONCE: usize = 3;

#[derive(Serialize)]
pub struct Status {
	connected: bool,
	loaded: bool,
}

#[tauri::command]
pub async fn scanner_status(app: AppHandle) -> Result<Status, String> {
	run(app, async |state| {
		let session = match open(&mut state.session).await {
			Ok(session) => session,
			Err(Error::NotFound) => {
				state.calibration = None;
				state.strip = None;
				return Ok(Status {
					connected: false,
					loaded: false,
				});
			}
			Err(e) => return Err(e.into()),
		};
		let loaded = loaded(session).await?;
		Ok(Status {
			connected: true,
			loaded,
		})
	})
	.await
}

#[tauri::command]
pub async fn preview(app: AppHandle, film: String) -> Result<Response, String> {
	let film: Film = film.parse()?;
	run(app, async move |state| {
		previewing::preview(state, film).await.map(Response::new)
	})
	.await
}

/// Answers warnings. Fails when [`cancel`]led.
#[tauri::command]
pub async fn scan(
	app: AppHandle,
	starts: Vec<usize>,
	frames: Vec<usize>,
	focus: Vec<(f32, f32)>,
	calibration: Option<CalibrationRect>,
	film: String,
	resolution: u16,
	clean: bool,
	album_prefix: String,
	page: Option<u32>,
	film_stock: String,
	on_scanned: Channel<InvokeResponseBody>,
	on_progress: Channel<scanning::Progress>,
) -> Result<Vec<String>, String> {
	let film: Film = film.parse()?;
	scanning::CANCELLED.store(false, Ordering::Relaxed);
	run(app, async move |state| {
		scanning::scan(
			state,
			&starts,
			&frames,
			&focus,
			calibration,
			film,
			resolution,
			clean,
			album_prefix,
			page,
			film_stock,
			&on_scanned,
			&on_progress,
		)
		.await
	})
	.await
}

/// Asks the running scan to stop, without waiting for it.
#[tauri::command]
pub fn cancel() {
	scanning::CANCELLED.store(true, Ordering::Relaxed);
}

/// Answers the levels of the scan of window `index` when cropped to `crop`.
#[tauri::command]
pub async fn measure(index: usize, crop: Crop) -> Result<[[u16; 2]; 4], String> {
	let scan = SCANS.lock().unwrap().get(&index).cloned();
	let scan = scan.ok_or("The scan is gone")?;
	tauri::async_runtime::spawn_blocking(move || scan.levels(&crop))
		.await
		.map_err(|e| e.to_string())
}

/// Saves the scans of `frames` as `name-page/name-page_Rrow_Fframe.tiff`, the page in three
/// digits, in `klatka` in the pictures directory, without waiting for the scanner. Unless told to
/// `replace` files, saves nothing when some exist and answers their names.
#[tauri::command]
pub async fn save(
	app: AppHandle,
	name: String,
	page: u32,
	row: u32,
	film: String,
	film_stock: String,
	frames: Vec<saving::Frame>,
	replace: bool,
) -> Result<Vec<String>, String> {
	let film: Film = film.parse()?;
	if name.contains('/') || name.starts_with('.') {
		return Err("The name can't contain a slash or start with a dot".into());
	}
	if page > 999 {
		return Err("The page number must be from 0 to 999".into());
	}
	let page = format!("{name}-{page:03}");
	let pictures = app.path().picture_dir().map_err(|e| e.to_string())?;
	let folder = pictures.join(format!("klatka/{page}"));
	let names: Vec<_> = frames
		.iter()
		.map(|frame| format!("{page}_R{row}_F{}.tiff", frame.index + 1))
		.collect();
	if !replace {
		let existing: Vec<_> = names
			.iter()
			.filter(|name| folder.join(name).exists())
			.cloned()
			.collect();
		if !existing.is_empty() {
			return Ok(existing);
		}
	}
	let scans = SCANS.lock().unwrap().clone();
	tauri::async_runtime::spawn_blocking(move || {
		fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
		let save = |frame: &saving::Frame, name: &String| -> Result<(), String> {
			let scan = scans.get(&frame.index).ok_or("The scan is gone")?;
			let file = folder.join(name);
			saving::save(scan, frame, film, &film_stock, &file)
				.map_err(|e| format!("{}: {e}", file.display()))
		};
		let save = &save;
		let files: Vec<_> = frames.iter().zip(&names).collect();
		let mut result = Ok(());
		// A failed frame doesn't keep the others from being saved
		for batch in files.chunks(SAVED_AT_ONCE) {
			result = result.and(thread::scope(|scope| {
				let jobs: Vec<_> = batch
					.iter()
					.map(|&(frame, name)| scope.spawn(move || save(frame, name)))
					.collect();
				jobs.into_iter().try_for_each(|job| job.join().unwrap())
			}));
		}
		result.map(|()| Vec::new())
	})
	.await
	.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn eject(app: AppHandle) -> Result<(), String> {
	run(app, async |state| {
		match open(&mut state.session).await?.eject().await {
			Ok(_) | Err(Error::Media(Intervention::NoMedium)) => Ok(()),
			Err(e) => Err(e.into()),
		}
	})
	.await
}
