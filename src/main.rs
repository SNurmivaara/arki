use clap::{Parser, Subcommand};
use tracing_subscriber::EnvFilter;

use arki::{AppState, auth, config::Config, db, digest, push::Vapid, router, sync};

#[derive(Parser)]
#[command(version, about = "Arki: household chores, shopping list and pantry")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    #[arg(long, env = "DATABASE_URL", global = true, hide_env_values = true)]
    database_url: Option<String>,
    #[arg(
        long,
        env = "ARKI_PUBLIC_URL",
        global = true,
        default_value = "http://localhost:8080"
    )]
    public_url: String,
    #[arg(long, env = "ARKI_BIND", global = true, default_value = "0.0.0.0:8080")]
    bind: String,
    #[arg(long, env = "ARKI_TZ", global = true, default_value = "UTC")]
    tz: String,
    #[arg(
        long,
        env = "ARKI_VAPID_PRIVATE_KEY",
        global = true,
        hide_env_values = true
    )]
    vapid_private_key: Option<String>,
    /// Contact URL or mailto: sent to push services. Defaults to the public URL.
    #[arg(long, env = "ARKI_VAPID_SUBJECT", global = true)]
    vapid_subject: Option<String>,
}

#[derive(Subcommand)]
enum Command {
    /// Run the web server (default).
    Serve,
    /// Print a one-time link that pairs a device to a member, creating the member if needed.
    Pair {
        #[arg(long)]
        member: String,
    },
    /// Generate a VAPID key pair for push notifications.
    VapidKeys,
    /// Exit 0 if the local server answers. For container health checks.
    Healthcheck,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "arki=info,tower_http=warn".into()),
        )
        .init();
    let cli = Cli::parse();

    if let Some(Command::Healthcheck) = cli.command {
        let port = cli.bind.rsplit(':').next().unwrap_or("8080");
        let res = reqwest::get(format!("http://127.0.0.1:{port}/api/health")).await?;
        anyhow::ensure!(res.status().is_success(), "unhealthy: {}", res.status());
        return Ok(());
    }

    if let Some(Command::VapidKeys) = cli.command {
        let (private, public) = Vapid::generate();
        println!("ARKI_VAPID_PRIVATE_KEY={private}");
        println!("# public key (served to browsers automatically): {public}");
        return Ok(());
    }

    let database_url = cli
        .database_url
        .ok_or_else(|| anyhow::anyhow!("DATABASE_URL is required"))?;
    let config = Config::new(
        &cli.public_url,
        &cli.tz,
        cli.vapid_private_key.as_deref(),
        cli.vapid_subject.as_deref(),
    )?;
    let pool = db::connect(&database_url).await?;

    if let Some(Command::Pair { member }) = cli.command {
        let member_id = auth::find_or_create_member(&pool, &member).await?;
        let code = auth::issue_pair_code(&pool, &config.public_url, member_id).await?;
        println!("Open on the phone: {}", code.url);
        println!("Or type the code:  {}", code.code);
        println!(
            "Valid until {} (single use)",
            code.expires_at.format("%H:%M UTC")
        );
        return Ok(());
    }

    if config.vapid.is_none() {
        tracing::warn!("ARKI_VAPID_PRIVATE_KEY not set: push reminders are disabled");
    }
    let state = AppState::new(pool.clone(), config);
    tokio::spawn(sync::listen(pool, state.changes.clone()));
    tokio::spawn(digest::run(state.clone()));

    let listener = tokio::net::TcpListener::bind(&cli.bind).await?;
    tracing::info!("listening on {}", cli.bind);
    axum::serve(listener, router(state))
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}
