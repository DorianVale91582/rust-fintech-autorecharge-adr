use reqwest::{Method, StatusCode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::env;
use std::fmt;
use std::time::Duration;

const BASE_URL: &str = "https://api.infrai.cc/v1";

#[derive(Debug, Clone, Deserialize)]
pub struct EnvelopeError {
    pub code: String,
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Envelope<T> {
    ok: bool,
    data: Option<T>,
    error: Option<EnvelopeError>,
    metadata: Option<serde_json::Value>,
}

#[derive(Debug)]
pub enum InfraiError {
    MissingApiKey,
    Transport(reqwest::Error),
    Decode(reqwest::Error),
    Api {
        status: StatusCode,
        error: EnvelopeError,
    },
    MissingData {
        status: StatusCode,
        metadata: Option<serde_json::Value>,
    },
}

impl fmt::Display for InfraiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingApiKey => write!(f, "INFRAI_API_KEY is not set"),
            Self::Transport(err) => write!(f, "transport error: {err}"),
            Self::Decode(err) => write!(f, "decode error: {err}"),
            Self::Api { status, error } => {
                if let Some(message) = &error.message {
                    write!(f, "api error {} {}: {}", status.as_u16(), error.code, message)
                } else {
                    write!(f, "api error {} {}", status.as_u16(), error.code)
                }
            }
            Self::MissingData { status, .. } => write!(f, "api response {} had no data", status.as_u16()),
        }
    }
}

impl std::error::Error for InfraiError {}

#[derive(Clone)]
pub struct InfraiClient {
    http: reqwest::Client,
    api_key: String,
}

#[derive(Debug, Deserialize)]
pub struct BalanceData {
    pub balance: f64,
}

#[derive(Debug, Serialize)]
pub struct ConfigureAutorechargeRequest {
    pub trigger_balance: f64,
    pub recharge_amount: f64,
}

#[derive(Debug, Deserialize)]
pub struct ConfigureAutorechargeData {
    #[serde(flatten)]
    pub raw: serde_json::Value,
}

#[derive(Debug, Serialize)]
pub struct TopupRequest {
    pub amount: f64,
    pub idempotency_key: String,
}

#[derive(Debug, Deserialize)]
pub struct TopupData {
    #[serde(flatten)]
    pub raw: serde_json::Value,
}

#[derive(Debug, Serialize)]
pub struct EmailSendRequest {
    pub to: String,
    pub subject: String,
    pub body: String,
}

#[derive(Debug, Deserialize)]
pub struct EmailSendData {
    pub message_id: String,
}

impl InfraiClient {
    pub fn from_env() -> Result<Self, InfraiError> {
        let api_key = env::var("INFRAI_API_KEY").map_err(|_| InfraiError::MissingApiKey)?;
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(InfraiError::Transport)?;
        Ok(Self { http, api_key })
    }

    pub async fn account_balance(&self) -> Result<BalanceData, InfraiError> {
        self.send::<(), BalanceData>(Method::GET, "/account/balance", None)
            .await
    }

    pub async fn account_autorecharge_configure(
        &self,
        request: &ConfigureAutorechargeRequest,
    ) -> Result<ConfigureAutorechargeData, InfraiError> {
        self.send(Method::PUT, "/account/autorecharge/configure", Some(request))
            .await
    }

    pub async fn account_topup(&self, request: &TopupRequest) -> Result<TopupData, InfraiError> {
        self.send(Method::POST, "/account/topup", Some(request)).await
    }

    pub async fn email_send(&self, request: &EmailSendRequest) -> Result<EmailSendData, InfraiError> {
        self.send(Method::POST, "/email/send", Some(request)).await
    }

    async fn send<B, T>(&self, method: Method, path: &str, body: Option<&B>) -> Result<T, InfraiError>
    where
        B: Serialize + ?Sized,
        T: DeserializeOwned,
    {
        let url = format!("{BASE_URL}{path}");
        let mut attempt: u32 = 0;

        loop {
            let mut builder = self
                .http
                .request(method.clone(), &url)
                .bearer_auth(&self.api_key)
                .header("Accept", "application/json");

            if let Some(payload) = body {
                builder = builder.json(payload);
            }

            let response = builder.send().await.map_err(InfraiError::Transport)?;
            let status = response.status();
            let retry_after = response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok());

            let envelope: Envelope<T> = response.json().await.map_err(InfraiError::Decode)?;

            if !envelope.ok {
                if status == StatusCode::TOO_MANY_REQUESTS && attempt < 3 {
                    let seconds = retry_after.unwrap_or_else(|| 1_u64 << attempt);
                    tokio::time::sleep(Duration::from_secs(seconds)).await;
                    attempt += 1;
                    continue;
                }

                let error = envelope.error.unwrap_or(EnvelopeError {
                    code: "UNKNOWN_ERROR".to_string(),
                    message: None,
                });
                return Err(InfraiError::Api { status, error });
            }

            if let Some(data) = envelope.data {
                return Ok(data);
            }

            return Err(InfraiError::MissingData {
                status,
                metadata: envelope.metadata,
            });
        }
    }
}

pub struct InfraiNamespace {
    pub account: AccountNamespace,
    pub email: EmailNamespace,
}

pub struct AccountNamespace;
pub struct AccountAutorechargeNamespace;
pub struct EmailNamespace;

impl InfraiNamespace {
    pub fn new() -> Self {
        Self {
            account: AccountNamespace,
            email: EmailNamespace,
        }
    }
}

impl AccountNamespace {
    pub fn autorecharge(&self) -> AccountAutorechargeNamespace {
        AccountAutorechargeNamespace
    }

    pub fn balance(&self) -> &'static str {
        "infrai.account.balance"
    }

    pub fn topup(&self) -> &'static str {
        "infrai.account.topup"
    }
}

impl AccountAutorechargeNamespace {
    pub fn configure(&self) -> &'static str {
        "infrai.account.autorecharge.configure"
    }
}

impl EmailNamespace {
    pub fn send(&self) -> &'static str {
        "infrai.email.send"
    }
}
