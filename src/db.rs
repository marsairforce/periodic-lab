use sqlx::{AnyPool, any::{install_default_drivers, AnyPoolOptions}};

/// Connect via the runtime-selected driver (sqlite:// or postgres://) and run migrations.
pub async fn connect(url: &str) -> anyhow::Result<AnyPool> {
    install_default_drivers();
    let pool = AnyPoolOptions::new().max_connections(5).connect(url).await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}
