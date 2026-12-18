//! star_rank command line. All the work is in the library (see lib.rs for the map).
use std::io::Write;

fn main() {
    let mut args: Vec<String> = Vec::new();
    for a in std::env::args_os().skip(1) {
        match a.into_string() {
            Ok(s) => args.push(s),
            Err(_) => {
                // a file name that is not UTF-8 would be read as another name: stop before anything is read or written
                eprintln!("error: an argument is not valid UTF-8 (file names and options must be UTF-8)");
                std::process::exit(2);
            }
        }
    }
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let code = star_rank::cli::run(&args, None, None, &mut out, &mut std::io::stderr());
    let _ = out.flush();
    drop(out);
    std::process::exit(code);
}
