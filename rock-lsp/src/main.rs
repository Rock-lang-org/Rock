mod cli;
mod diagnostics;
mod handlers;
mod position;
mod state;

use clap::Parser;
use tower_lsp::{LspService, Server};

use cli::{Args, Settings};
use handlers::Backend;

fn runtime() -> std::io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_multi_thread()
        // Recursive compiler passes exceed Tokio's default stack on ordinary projects.
        // This also covers spawn_blocking analysis and snapshot drops on async workers.
        .thread_stack_size(32 * 1024 * 1024)
        .enable_all()
        .build()
}

fn main() -> std::io::Result<()> {
    let settings = Settings::from(Args::parse());
    runtime()?.block_on(async move {
        let stdin = tokio::io::stdin();
        let stdout = tokio::io::stdout();
        let (service, socket) = LspService::new(|client| Backend::new(client, settings));
        Server::new(stdin, stdout, socket).serve(service).await;
    });
    Ok(())
}

#[cfg(test)]
mod tests;
