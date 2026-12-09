#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = markdown_sheet_lib::cli::try_run(&args) {
        std::process::exit(code);
    }
    markdown_sheet_lib::run()
}
