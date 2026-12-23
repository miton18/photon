//! CAST SESSIONS — temporary image links a TV can open without an account.
//!
//! A Chromecast or a DLNA renderer downloads the picture by itself, so it needs a
//! URL that works outside the user's session. Handing it the session token would
//! give the TV the whole account; a public album link would never expire. A cast
//! session sits in between: a random token that unlocks only the photos being
//! cast, for [`CAST_TTL_SECS`], and that is deleted when casting stops. The user's
//! access is re-checked on every fetch, so unsharing an album or disabling the
//! account takes effect at once.

use std::borrow::Cow;
use std::io::Cursor;

use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::{Method, StatusCode, header},
    response::IntoResponse,
};
use image::{DynamicImage, ImageDecoder, ImageReader};

use crate::auth::{AuthUser, DbOptionExt, DbResultExt};
use crate::handlers::Shared;
use crate::models::Photo;
use crate::transcode::MediaFormat;

/// How long the links of a cast stay valid: a long evening of slideshow.
pub const CAST_TTL_SECS: i64 = 6 * 3600;

/// Most photos one request may name explicitly (an album has no limit).
const MAX_PHOTO_IDS: usize = 1000;

/// Largest image sent to a TV; `?w=&h=` can only ask for less.
const MAX_WIDTH: u32 = 1920;
const MAX_HEIGHT: u32 = 1080;

const MEDIA_PREFIX: &str = "/api/cast/media/";

/// POST /api/cast/sessions body: exactly one of the two fields.
#[derive(serde::Deserialize)]
pub struct CreateCastSession {
    #[serde(default)]
    pub album_id: Option<String>,
    #[serde(default)]
    pub photo_ids: Option<Vec<String>>,
}

#[derive(serde::Serialize)]
pub struct CastItem {
    pub photo_id: String,
    pub title: String,
    /// Always a JPEG, at most 1920x1080. `?w=&h=` asks for a smaller one.
    pub url: String,
}

#[derive(serde::Serialize)]
pub struct CastSession {
    pub token: String,
    pub expires_at: String,
    /// `PHOTON_PUBLIC_URL` when set. Otherwise the client prefixes the item URLs
    /// with the address it uses to reach the server.
    pub base_url: Option<String>,
    pub items: Vec<CastItem>,
}

fn is_video(p: &Photo) -> bool {
    let ext = p.filename.rsplit('.').next().unwrap_or("");
    p.kind == "video" || MediaFormat::from_ext(ext).is_some_and(|f| f.is_video())
}

/// `path` with the token of a cast media URL hidden, for the logs.
pub fn mask_token(path: &str) -> Cow<'_, str> {
    match path.strip_prefix(MEDIA_PREFIX).and_then(|rest| rest.split_once('/')) {
        Some((_, file)) => Cow::Owned(format!("{MEDIA_PREFIX}***/{file}")),
        None => Cow::Borrowed(path),
    }
}

/// POST /api/cast/sessions — mint the links for one album or a list of photos.
/// Videos, vaulted photos and photos the caller may not read are left out; 404
/// when nothing remains to show. An album also leaves out trashed and archived
/// photos, like everywhere else.
pub async fn create_session(
    State(st): State<Shared>,
    Extension(actor): Extension<AuthUser>,
    Json(body): Json<CreateCastSession>,
) -> Result<(StatusCode, Json<CastSession>), StatusCode> {
    let (pool, config) = {
        let g = st.read().await;
        (g.persistence.clone().or_500()?, g.storage_ctx())
    };
    let is_admin = pool.get_user(&actor.0).await.or_500()?.is_some_and(|u| u.is_admin);

    let (ids, from_album) = match (body.album_id, body.photo_ids) {
        (Some(album_id), None) => {
            let path = format!("/api/albums/{album_id}");
            crate::auth::authorize(&pool, &config, &actor.0, is_admin, &Method::GET, &path).await?;
            (pool.get_album(&album_id).await.or_500()?.or_404()?.photo_ids, true)
        }
        (None, Some(ids)) if ids.len() <= MAX_PHOTO_IDS => (ids, false),
        _ => return Err(StatusCode::BAD_REQUEST),
    };
    let photos: Vec<Photo> = crate::auth::readable_photos(&pool, &actor.0, is_admin, &ids)
        .await?
        .into_iter()
        .filter(|p| !is_video(p))
        .filter(|p| !from_album || (p.deleted_at.is_none() && !p.archived))
        .collect();
    if photos.is_empty() {
        return Err(StatusCode::NOT_FOUND);
    }

    let token = crate::state::random_hex(32);
    let ids: Vec<String> = photos.iter().map(|p| p.id.clone()).collect();
    pool.insert_cast_session(&token, &actor.0, &ids).await.or_500()?;
    let items = photos
        .into_iter()
        .map(|p| CastItem {
            url: format!("{MEDIA_PREFIX}{token}/{}.jpg", p.id),
            title: p.overrides.title.clone().filter(|t| !t.is_empty()).unwrap_or(p.filename),
            photo_id: p.id,
        })
        .collect();
    Ok((
        StatusCode::CREATED,
        Json(CastSession {
            token,
            expires_at: crate::state::rfc3339_secs_ago(-CAST_TTL_SECS),
            base_url: std::env::var("PHOTON_PUBLIC_URL")
                .ok()
                .map(|u| u.trim_end_matches('/').to_string())
                .filter(|u| !u.is_empty()),
            items,
        }),
    ))
}

/// DELETE /api/cast/sessions/{token} — casting is over, kill the links.
/// Idempotent, and only effective on the caller's own sessions.
pub async fn delete_session(
    State(st): State<Shared>,
    Extension(actor): Extension<AuthUser>,
    Path(token): Path<String>,
) -> Result<StatusCode, StatusCode> {
    let pool = st.read().await.persistence.clone().or_500()?;
    pool.delete_cast_session(&token, &actor.0).await.or_500()?;
    Ok(StatusCode::NO_CONTENT)
}

/// Requested box; anything missing or larger falls back to the maximum.
#[derive(serde::Deserialize)]
pub struct MediaQuery {
    #[serde(default)]
    pub w: Option<u32>,
    #[serde(default)]
    pub h: Option<u32>,
}

/// GET /api/cast/media/{token}/{photo_id}.jpg — PUBLIC. The image a TV displays.
/// Every refusal is a 404, so the answer says nothing about what exists.
pub async fn media(
    State(st): State<Shared>,
    Path((token, file)): Path<(String, String)>,
    Query(q): Query<MediaQuery>,
) -> Result<impl IntoResponse, StatusCode> {
    let id = file.strip_suffix(".jpg").unwrap_or(&file).to_string();
    let (pool, config) = {
        let g = st.read().await;
        (g.persistence.clone().or_500()?, g.storage_ctx())
    };
    let user_id = pool.cast_session_user(&token, &id, CAST_TTL_SECS).await.or_500()?.or_404()?;
    let user = pool.get_user(&user_id).await.or_500()?.filter(|u| !u.disabled).or_404()?;
    let photo = crate::auth::readable_photos(&pool, &user.id, user.is_admin, &[id])
        .await?
        .pop()
        .or_404()?;

    let w = q.w.unwrap_or(MAX_WIDTH).clamp(1, MAX_WIDTH);
    let h = q.h.unwrap_or(MAX_HEIGHT).clamp(1, MAX_HEIGHT);
    let mut jpeg = None;
    if let Some((bytes, _)) = config.load_display_blob(&photo).await {
        jpeg = render(bytes, w, h).await?;
    }
    if jpeg.is_none() {
        // A RAW file the server cannot decode still has its thumbnail.
        let thumb = st.read().await.load_thumb(&photo.id).await;
        if let Some((bytes, _)) = thumb {
            jpeg = render(bytes, w, h).await?;
        }
    }
    let jpeg = jpeg.or_404()?;
    Ok(([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "no-store")], jpeg))
}

/// [`to_jpeg`] on the blocking pool; `None` when `bytes` cannot be decoded.
async fn render(bytes: Vec<u8>, w: u32, h: u32) -> Result<Option<Vec<u8>>, StatusCode> {
    tokio::task::spawn_blocking(move || to_jpeg(&bytes, w, h).ok())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

/// Decode, turn upright (a TV ignores EXIF orientation), fit within `w`x`h`
/// without upscaling, and encode as JPEG.
fn to_jpeg(bytes: &[u8], w: u32, h: u32) -> image::ImageResult<Vec<u8>> {
    let mut decoder = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?.into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut img = DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(orientation);
    if img.width() > w || img.height() > h {
        img = img.thumbnail(w, h);
    }
    let mut out = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88);
    // JPEG has no alpha channel, and edited photos are stored as PNG.
    img.into_rgb8().write_with_encoder(encoder)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_is_masked_in_logged_paths() {
        assert_eq!(mask_token("/api/cast/media/s3cret/ph_1.jpg"), "/api/cast/media/***/ph_1.jpg");
        assert_eq!(mask_token("/api/photos/ph_1/thumb"), "/api/photos/ph_1/thumb");
    }

    #[test]
    fn to_jpeg_fits_flattens_alpha_and_never_upscales() {
        let mut png = Vec::new();
        DynamicImage::new_rgba8(400, 200)
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let fitted = image::load_from_memory(&to_jpeg(&png, 100, 100).unwrap()).unwrap();
        assert_eq!((fitted.width(), fitted.height()), (100, 50));
        let same = image::load_from_memory(&to_jpeg(&png, 1920, 1080).unwrap()).unwrap();
        assert_eq!((same.width(), same.height()), (400, 200));
        assert!(to_jpeg(b"not an image", 10, 10).is_err());
    }
}
