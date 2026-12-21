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
        .connect(url)
        .await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}
