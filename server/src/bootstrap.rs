//! First-run account setup.
//!
//! An empty database gets ONE administrator, from `PHOTON_ADMIN_EMAIL` /
//! `PHOTON_ADMIN_PASSWORD`. Without a password, a random one is generated and
//! printed once. The demo library, whose passwords are public, is only seeded when
//! `PHOTON_DEMO` asks for it.

use crate::db::Persistence;
use crate::models::User;
use crate::state;

const DEFAULT_ADMIN_EMAIL: &str = "admin@localhost";

#[derive(Default)]
pub struct Config {
    pub demo: bool,
    pub admin_email: Option<String>,
    pub admin_password: Option<String>,
}

impl Config {
    pub fn from_env() -> Self {
        let var = |name| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
        Self {
            demo: var("PHOTON_DEMO").is_some_and(|v| matches!(v.trim(), "1" | "true")),
            admin_email: var("PHOTON_ADMIN_EMAIL").map(|v| v.trim().to_string()),
            admin_password: var("PHOTON_ADMIN_PASSWORD"),
        }
    }
}

/// Set up the initial accounts of an empty database. On an existing one, change
/// nothing and only warn about demo accounts left with their public password.
pub async fn run(p: &Persistence, secret: &[u8], config: Config) -> Result<(), sqlx::Error> {
    if p.is_empty().await? {
        if config.demo {
            tracing::warn!("PHOTON_DEMO is set: seeding demo accounts with PUBLIC passwords");
            let mut demo = state::seed_demo(secret);
            demo.persistence = Some(p.clone());
            demo.persist_seed().await;
        } else {
            create_admin(p, secret, config).await?;
        }
        return Ok(());
    }

    tracing::info!("postgres: existing DB");
    if !config.demo {
        let exposed = state::exposed_demo_accounts(&p.load_users().await?, secret);
        if !exposed.is_empty() {
            tracing::warn!(
                "demo accounts still accept their PUBLIC password: {}. Change these passwords, \
                 or disable the accounts, before exposing this server.",
                exposed.join(", ")
            );
        }
    }
    Ok(())
}

async fn create_admin(p: &Persistence, secret: &[u8], config: Config) -> Result<(), sqlx::Error> {
    let email = config.admin_email.unwrap_or_else(|| DEFAULT_ADMIN_EMAIL.to_string());
    let generated = config.admin_password.is_none();
    let password = config.admin_password.unwrap_or_else(|| state::random_hex(12));
    let mut admin = User {
        // Fixed id, so instances racing on one empty database create a single admin.
        id: "usr_admin".to_string(),
        name: "admin".to_string(),
        email,
        avatar_url: String::new(),
        password_hash: None,
        salt: String::new(),
        pepper: String::new(),
        is_admin: true,
        disabled: false,
        quota_mb: None,
        partners: Vec::new(),
        totp_secret: None,
    };
    admin.set_password(secret, state::random_hex(32), &password);
    if !p.insert_first_admin(&admin).await? {
        return Ok(()); // another instance just created it
    }
    tracing::info!("postgres: empty DB, administrator {} created", admin.email);
    if generated {
        // Straight to stdout: a RUST_LOG filter must not swallow the only copy.
        println!(
            "\n  Photon administrator created\n    login:    {}\n    password: {password}\n  \
             This password is shown only once.\n",
            admin.email
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::PgPool;

    const SECRET: &[u8] = b"a-production-secret";

    #[sqlx::test(migrations = "./migrations")]
    async fn empty_db_gets_only_the_configured_admin(pool: PgPool) {
        let p = Persistence::from_pool(pool);
        let config = || Config {
            admin_email: Some("me@example.com".into()),
            admin_password: Some("s3cret-pass".into()),
            ..Config::default()
        };
        run(&p, SECRET, config()).await.unwrap();
        // A restart must not touch the accounts.
        run(&p, SECRET, Config { admin_password: Some("other".into()), ..config() }).await.unwrap();

        let users = p.load_users().await.unwrap();
        assert_eq!(users.len(), 1);
        assert_eq!(users[0].email, "me@example.com");
        assert!(users[0].is_admin);
        assert!(users[0].verify_password(SECRET, "s3cret-pass"));
        assert!(p.load_photos().await.unwrap().is_empty());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn concurrent_first_boots_create_one_admin(pool: PgPool) {
        let p = Persistence::from_pool(pool);
        let boot = || run(&p, SECRET, Config::default());
        let (a, b) = tokio::join!(boot(), boot());
        a.unwrap();
        b.unwrap();
        assert_eq!(p.load_users().await.unwrap().len(), 1);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn demo_logins_verify_with_the_servers_secret(pool: PgPool) {
        let p = Persistence::from_pool(pool);
        run(&p, SECRET, Config { demo: true, ..Config::default() }).await.unwrap();
        let mut users = p.load_users().await.unwrap();
        assert_eq!(state::exposed_demo_accounts(&users, SECRET).len(), 4);
        // An account whose password was changed is no longer reported.
        for u in users.iter_mut().filter(|u| u.id == "usr_alice") {
            u.set_password(SECRET, state::random_hex(32), "changed");
        }
        assert_eq!(state::exposed_demo_accounts(&users, SECRET).len(), 3);
    }
}
