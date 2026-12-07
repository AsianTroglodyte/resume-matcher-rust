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
