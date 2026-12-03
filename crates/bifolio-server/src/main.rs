//! Binary entry point for the Bifolio multi-tenant Web CAT & TMS server.

use std::process::ExitCode;

use bifolio_server::config::ServerConfig;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("bifolio_server=info,tower_http=info")),
        )
        .init();

    let config = match ServerConfig::from_env() {
        Ok(cfg) => cfg,
        Err(err) => {
            eprintln!("bifolio-server configuration error: {err}");
            return ExitCode::from(1);
        }
    };

    if let Err(err) = bifolio_server::serve(config).await {
        eprintln!("bifolio-server fatal error: {err}");
        return ExitCode::from(1);
    }

    ExitCode::SUCCESS
}
