mod exec;
mod model;
mod ui;

mod app;
use app::run;

fn main() {
    if let Err(e) = run() {
        eprintln!("cma crashed: {e:?}");
        std::process::exit(1);
    }
}
