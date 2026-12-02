mod cli;
mod commands;

#[cfg(test)]
mod tests;

fn main() {
    match cli::run() {
        Ok(cli::CliOutcome::Success) => {}
        Ok(cli::CliOutcome::Exit(code)) => std::process::exit(code),
        Err(e) => {
            eprintln!("Error: {}", e);
            std::process::exit(1);
        }
    }
}
