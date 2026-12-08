use laravel::config::Section;
use laravel::time::ExactDuration;

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
}

#[derive(Debug, Clone, Section)]
pub struct EvalService {
    #[env("EVAL_SERVICE_URL", default = "http://127.0.0.1:8001")]
    pub url: String,
    #[env("EVAL_SERVICE_TIMEOUT", seconds, default = 300)]
    pub timeout: ExactDuration,
}

#[derive(Debug, Clone, Section)]
pub struct AzureStorage {
    #[env("AZURE_STORAGE_ACCOUNT", default = "")]
    pub account: String,
    #[env("AZURE_STORAGE_CONTAINER", default = "resumes")]
    pub container: String,
    #[env("AZURE_CLIENT_ID", default = "")]
    pub client_id: String,
}

#[derive(Debug, Clone, Section)]
pub struct AppRelease {
    #[env("APP_VERSION", default = "dev")]
    pub version: String,
}

#[derive(Debug, Clone, Section)]
pub struct GoogleOAuth {
    #[env("GOOGLE_CLIENT_ID", default = "")]
    pub client_id: String,
    #[env("GOOGLE_CLIENT_SECRET", default = "")]
    pub client_secret: String,
    #[env("GOOGLE_REDIRECT_URI", default = "")]
    pub redirect_uri: String,
}
