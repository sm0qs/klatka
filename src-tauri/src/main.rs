mod scanner;

use tauri::Manager;

fn main() {
	tauri::Builder::default()
		.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
			let _ = app
				.get_webview_window("main")
				.expect("no main window")
				.set_focus();
		}))
		.plugin(tauri_plugin_prevent_default::debug())
		.manage(scanner::Scanner::default())
		.invoke_handler(tauri::generate_handler![
			scanner::commands::scanner_status,
			scanner::commands::preview,
			scanner::commands::scan,
			scanner::commands::cancel,
			scanner::commands::measure,
			scanner::commands::save,
			scanner::commands::eject,
		])
		.run(tauri::generate_context!())
		.expect("error while running tauri application");
}
