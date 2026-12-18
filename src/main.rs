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
    // The work runs on a thread with a 64 MiB stack: reading a JSON file nested up to the limit (800 levels) needs more than the
    // 1 MiB main-thread stack that Windows gives a program (it ended with a stack overflow there), and the same size everywhere keeps the
    // systems alike.
    let worker = std::thread::Builder::new().stack_size(64 << 20).spawn(move || {
        let stdout = std::io::stdout();
        let mut out = stdout.lock();
        let code = star_rank::cli::run(&args, None, None, &mut out, &mut std::io::stderr());
        let _ = out.flush();
        code
    });
    let code = match worker.map(|h| h.join()) {
        Ok(Ok(code)) => code,
        Ok(Err(_)) => 1, // the panic message is already on stderr
        Err(e) => {
            eprintln!("error: could not start the worker thread: {e}");
            2
        }
    };
    std::process::exit(code);
}
