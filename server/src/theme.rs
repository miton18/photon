//! THEME — the look an account picked, followed by all its devices.
//!
//! A device may pick a theme while offline and send it much later, so the client
//! says when the choice was made and the most recent choice wins, whatever the
//! order of arrival. The server does not know the list of themes: it stores any
//! well-formed identifier, so that an app newer than the server can still sync.
//! A client that does not know the identifier shows its default theme.

use axum::{Extension, Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};

use crate::auth::{AuthUser, DbOptionExt, DbResultExt};
use crate::handlers::Shared;

const MAX_ID_LEN: usize = 40;

/// PUT /api/me/theme body.
#[derive(Debug, Deserialize)]
pub struct ChooseTheme {
    pub theme: String,
    /// When the person chose, on their device (Unix milliseconds).
    pub chosen_at: i64,
}

/// The account's current choice; both fields are null until one is made.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct ThemeChoice {
    pub theme: Option<String>,
    pub chosen_at: Option<i64>,
}

/// Lowercase letters, digits and inner hyphens: `chambre-noire`.
fn is_theme_id(id: &str) -> bool {
    id.len() <= MAX_ID_LEN
        && id
            .split('-')
            .all(|w| !w.is_empty() && w.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
}

/// GET /api/me/theme
pub async fn get_theme(
    State(st): State<Shared>,
    Extension(actor): Extension<AuthUser>,
) -> Result<Json<ThemeChoice>, StatusCode> {
    let pool = st.read().await.persistence.clone().or_500()?;
    Ok(Json(pool.get_theme(&actor.0).await.or_500()?))
}

/// PUT /api/me/theme — record a choice unless a more recent one is known, and
/// return the choice that stands. Safe to retry. A device whose clock runs ahead
/// cannot lock the others out: its time is brought back to the server's.
pub async fn put_theme(
    State(st): State<Shared>,
    Extension(actor): Extension<AuthUser>,
    Json(body): Json<ChooseTheme>,
) -> Result<Json<ThemeChoice>, StatusCode> {
    if !is_theme_id(&body.theme) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let pool = st.read().await.persistence.clone().or_500()?;
    let chosen_at = body.chosen_at.clamp(0, crate::state::now_millis());
    pool.put_theme(&actor.0, &body.theme, chosen_at).await.or_500()?;
    Ok(Json(pool.get_theme(&actor.0).await.or_500()?))
}

#[cfg(test)]
mod tests {
    use super::is_theme_id;

    #[test]
    fn theme_ids_are_short_slugs() {
        for ok in ["sepia", "chambre-noire", "theme-2"] {
            assert!(is_theme_id(ok), "{ok}");
        }
        for bad in ["", "Sepia", "sépia", "-sepia", "a--b", "a b", "a\"b", &"a".repeat(41)] {
            assert!(!is_theme_id(bad), "{bad}");
        }
    }
}
