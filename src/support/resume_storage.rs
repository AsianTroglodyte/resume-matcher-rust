use std::io;
use std::time::Duration;

use laravel::http::{UploadedFile, client};
use laravel::storage;
use serde::Deserialize;
use uuid::Uuid;

use crate::config::services::AzureStorage;

const IMDS_ENDPOINT: &str = "http://169.254.169.254/metadata/identity/oauth2/token";
const STORAGE_RESOURCE: &str = "https://storage.azure.com/";
const BLOB_API_VERSION: &str = "2021-08-06";
const MAX_RESUME_BYTES: usize = 32 * 1024 * 1024;

#[derive(Deserialize)]
struct ImdsToken {
    access_token: String,
}

fn azure_config() -> Option<AzureStorage> {
    let app_config = laravel::config();
    let cfg = app_config.section::<AzureStorage>();
    let account = cfg.account.trim();
    if account.is_empty() {
        None
    } else {
        Some(AzureStorage {
            account: account.to_string(),
            container: cfg.container.trim().to_string(),
            client_id: cfg.client_id.trim().to_string(),
        })
    }
}

fn blob_url(cfg: &AzureStorage, path: &str) -> String {
    let trimmed = path.trim_start_matches('/');
    format!(
        "https://{}.blob.core.windows.net/{}/{}",
        cfg.account, cfg.container, trimmed
    )
}

async fn fetch_storage_token(cfg: &AzureStorage) -> laravel::Result<String> {
    let mut request = client::get(IMDS_ENDPOINT)
        .timeout(Duration::from_secs(5))
        .header("Metadata", "true")
        .query([("api-version", "2018-02-01"), ("resource", STORAGE_RESOURCE)]);

    if !cfg.client_id.is_empty() {
        request = request.query([("client_id", cfg.client_id.as_str())]);
    }

    let response = request.await?.ensure_successful()?;
    let token: ImdsToken = response
        .json()
        .map_err(|err| io::Error::other(format!("Invalid IMDS token response: {err}")))?;
    Ok(token.access_token)
}

pub async fn store_uploaded_resume(file: &UploadedFile) -> laravel::Result<String> {
    let Some(cfg) = azure_config() else {
        return file.store("resumes/tmp").await;
    };

    let bytes = file.bytes().await?;
    if bytes.len() > MAX_RESUME_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Resume exceeds maximum allowed size.").into());
    }

    let client_ext = file
        .client_extension()
        .filter(|ext| !ext.is_empty() && ext.chars().all(|c| c.is_ascii_alphanumeric()));
    let detected_ext = file
        .extension()
        .filter(|ext| !ext.is_empty() && ext.chars().all(|c| c.is_ascii_alphanumeric()));
    let ext = match (detected_ext, client_ext) {
        // DOCX files are ZIP archives at the magic-byte level; keep .docx so parsers don't treat them as generic archives.
        (Some("zip"), Some(client)) if client.eq_ignore_ascii_case("docx") => client,
        (Some(detected), _) => detected,
        (None, Some(client)) => client,
        (None, None) => "bin",
    };
    let content_type = if ext.eq_ignore_ascii_case("docx") {
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
    } else {
        file.content_type()
            .or_else(|| file.client_content_type())
            .unwrap_or("application/octet-stream")
    };

    let blob_path = format!("resumes/tmp/{}.{}", Uuid::new_v4(), ext);
    let token = fetch_storage_token(&cfg).await?;

    client::put(blob_url(&cfg, &blob_path))
        .timeout(Duration::from_secs(30))
        .token(token)
        .header("x-ms-version", BLOB_API_VERSION)
        .header("x-ms-blob-type", "BlockBlob")
        .body(bytes, content_type)
        .await?
        .ensure_successful()?;

    Ok(blob_path)
}

pub async fn get_resume_bytes(path: &str) -> laravel::Result<Vec<u8>> {
    let Some(cfg) = azure_config() else {
        let bytes = storage::disk("local")?
            .get_with_limit(path, MAX_RESUME_BYTES as u64)
            .await?;
        return Ok(bytes.to_vec());
    };

    let token = fetch_storage_token(&cfg).await?;
    let response = client::get(blob_url(&cfg, path))
        .timeout(Duration::from_secs(30))
        .token(token)
        .header("x-ms-version", BLOB_API_VERSION)
        .await?
        .ensure_successful()?;

    let bytes = response.bytes();
    if bytes.len() > MAX_RESUME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Stored resume exceeds maximum allowed size.",
        )
        .into());
    }

    Ok(bytes.to_vec())
}

pub async fn delete_resume(path: &str) -> laravel::Result<()> {
    if path.is_empty() {
        return Ok(());
    }

    let Some(cfg) = azure_config() else {
        return storage::disk("local")?.delete(path).await;
    };

    let token = fetch_storage_token(&cfg).await?;
    let response = client::delete(blob_url(&cfg, path))
        .timeout(Duration::from_secs(15))
        .token(token)
        .header("x-ms-version", BLOB_API_VERSION)
        .await?;

    if response.status().as_u16() == 404 {
        return Ok(());
    }

    response.ensure_successful()?;
    Ok(())
}
