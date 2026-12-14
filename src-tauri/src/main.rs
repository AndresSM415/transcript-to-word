// No console window behind the app on Windows release builds; debug builds keep it for println!.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    transcript_to_word_lib::run()
}
