use sqlx::{PgPool, Postgres, Transaction};

/// Advisory lock key ("arki"). Writers that stamp `seq` hold it exclusively and
/// readers building a sync cursor hold it shared. Commit order then matches
/// seq order and a cursor can never skip a late commit.
const SEQ_LOCK: i64 = 0x6172_6b69;

pub async fn write_tx(pool: &PgPool) -> sqlx::Result<Transaction<'static, Postgres>> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(SEQ_LOCK)
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

pub async fn read_tx(pool: &PgPool) -> sqlx::Result<Transaction<'static, Postgres>> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock_shared($1)")
        .bind(SEQ_LOCK)
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

/// Wakes live clients once the surrounding transaction commits.
pub async fn notify_change(tx: &mut Transaction<'static, Postgres>) -> sqlx::Result<()> {
    sqlx::query("SELECT pg_notify('arki_changes', (SELECT last_value FROM change_seq)::text)")
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub async fn connect(url: &str) -> anyhow::Result<PgPool> {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(10)
        // Fail fast when Postgres is unreachable instead of hanging requests for 30s.
        .acquire_timeout(std::time::Duration::from_secs(5))
        .connect(url)
        .await?;
    let mut migrator = sqlx::migrate!("./migrations");
    // Migrations are additive only, so an older release still runs against a newer
    // schema. Without this, rolling back the image would refuse to start.
    migrator.set_ignore_missing(true);
    migrator.run(&pool).await?;
    Ok(pool)
}
