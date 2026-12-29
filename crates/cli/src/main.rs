use anyhow::Context;
use clap::{Parser, Subcommand};
use serde_json::{json, Value};

#[derive(Parser, Debug)]
#[command(name = "market-cli", about = "Operator CLI for the sportsbook market engine")]
struct Cli {
    #[arg(long, env = "API_BASE", default_value = "http://127.0.0.1:8080")]
    api: String,
    #[arg(long, env = "API_OPERATOR_KEY", default_value = "dev-operator-key")]
    api_key: String,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    Health,
    CreateEvent {
        #[arg(long)]
        sport: String,
        #[arg(long)]
        competition: String,
        #[arg(long)]
        home: String,
        #[arg(long)]
        away: String,
        #[arg(long)]
        start_time: String,
    },
    OpenMarket {
        id: String,
    },
    SuspendMarket {
        id: String,
        #[arg(long, default_value = "cli suspend")]
        reason: String,
    },
    SettleMarket {
        id: String,
    },
    ListMarkets,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let client = reqwest::Client::new();

    match cli.command {
        Command::Health => {
            let value: Value = client
                .get(format!("{}/health", cli.api))
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            println!("{}", serde_json::to_string_pretty(&value)?);
        }
        Command::CreateEvent {
            sport,
            competition,
            home,
            away,
            start_time,
        } => {
            let value = post(
                &client,
                &cli,
                "/v1/events",
                json!({
                    "sport": sport,
                    "competition": competition,
                    "home": home,
                    "away": away,
                    "start_time": start_time
                }),
            )
            .await?;
            println!("{}", serde_json::to_string_pretty(&value)?);
        }
        Command::OpenMarket { id } => {
            let value = post(&client, &cli, &format!("/v1/markets/{id}/open"), json!({})).await?;
            println!("{}", serde_json::to_string_pretty(&value)?);
        }
        Command::SuspendMarket { id, reason } => {
            let value = post(
                &client,
                &cli,
                &format!("/v1/markets/{id}/suspend"),
                json!({ "reason": reason }),
            )
            .await?;
            println!("{}", serde_json::to_string_pretty(&value)?);
        }
        Command::SettleMarket { id } => {
            let value = post(&client, &cli, &format!("/v1/markets/{id}/settle"), json!({})).await?;
            println!("{}", serde_json::to_string_pretty(&value)?);
        }
        Command::ListMarkets => {
            let value: Value = client
                .get(format!("{}/v1/markets", cli.api))
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            println!("{}", serde_json::to_string_pretty(&value)?);
        }
    }
    Ok(())
}

async fn post(client: &reqwest::Client, cli: &Cli, path: &str, body: Value) -> anyhow::Result<Value> {
    let response = client
        .post(format!("{}{path}", cli.api))
        .header("x-api-key", &cli.api_key)
        .json(&body)
        .send()
        .await
        .context("request failed")?;
    let status = response.status();
    let value: Value = response.json().await.unwrap_or_else(|_| json!({}));
    if !status.is_success() {
        anyhow::bail!("API {status}: {value}");
    }
    Ok(value)
}
