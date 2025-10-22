//! Binary entry: initializes and runs the app.

mod exec;
mod model;
mod ui;
pub mod app;

fn main() {
    if let Err(e) = app::run() {
        eprintln!("cma error: {e:?}");
        std::process::exit(1);
    }
}
