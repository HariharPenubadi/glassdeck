#[tokio::main]
async fn main() {
    glassdeck_agent::run_cli(glassdeck_agent::DEFAULT_PORT).await;
}