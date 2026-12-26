use std::process::ExitCode;

fn main() -> ExitCode {
    match perigee::cli::run(std::env::args_os()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}
