mod config;
mod core;
mod storage;

#[cfg(feature = "moderation")]
mod moderation;
#[cfg(feature = "points")]
mod points;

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

    if let Err(err) = core::run().await {
        error!("{err}");
        std::process::exit(1);
    }
}
