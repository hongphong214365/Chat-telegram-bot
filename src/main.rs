mod bot;
mod config;
mod conversation;
mod memory;
mod modes;
mod providers;
mod storage;
mod telegram;

use tracing::error;

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    if let Err(err) = bot::run().await {
        error!("{err}");
        std::process::exit(1);
    }
}
