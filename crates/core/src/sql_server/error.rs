use serde::Serialize;
use tiberius::{error::Error as DriverError, TokenError};

#[derive(Debug, Clone, Serialize)]
pub struct ServerDetail {
    pub number: u32,
    pub severity: u8,
    pub state: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub procedure: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
}

/// A normalized `ChainErrorCode` plus the SQL Server specific `reason` and, for
/// errors the server raised, its own detail. Never contains credentials.
#[derive(Debug, Clone, Serialize)]
pub struct SqlServerError {
    pub code: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server: Option<ServerDetail>,
}

const LOGIN_FAILED: u32 = 18456;

impl SqlServerError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, reason: None, message: message.into(), server: None }
    }

    pub fn with_reason(code: &'static str, reason: &'static str, message: impl Into<String>) -> Self {
        Self { code, reason: Some(reason), message: message.into(), server: None }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new("INVALID_ARGUMENT", message)
    }

    pub fn not_found(what: &str) -> Self {
        Self::new("NOT_FOUND", format!("No such {what}."))
    }

    pub fn busy() -> Self {
        Self::new("UNAVAILABLE", "The session is running another request.")
    }

    pub fn session_lost() -> Self {
        Self::with_reason("UNAVAILABLE", "SESSION_LOST", "The session was lost; open a new one.")
    }

    pub fn connect_timeout() -> Self {
        Self::with_reason("TIMEOUT", "CONNECT_TIMEOUT", "The server did not answer in time.")
    }

    fn certificate_untrusted() -> Self {
        Self::with_reason(
            "UNAVAILABLE",
            "CERTIFICATE_UNTRUSTED",
            "The server's certificate is not trusted. Trust it for this connection, or install a certificate issued by a trusted authority.",
        )
    }

    pub fn from_server(error: &TokenError) -> Self {
        let detail = ServerDetail {
            number: error.code(),
            severity: error.class(),
            state: error.state(),
            procedure: Some(error.procedure().to_string()).filter(|p| !p.is_empty()),
            line: Some(error.line()).filter(|l| *l > 0),
        };
        let (code, reason) = if error.code() == LOGIN_FAILED {
            ("PERMISSION_DENIED", "LOGIN_FAILED")
        } else {
            ("NATIVE_FAILURE", "SQL_ERROR")
        };
        Self { code, reason: Some(reason), message: error.message().to_string(), server: Some(detail) }
    }

    pub fn from_driver(error: &DriverError) -> Self {
        match error {
            DriverError::Server(e) => Self::from_server(e),
            DriverError::Io { message, .. } if looks_like_certificate_problem(message) => Self::certificate_untrusted(),
            DriverError::Io { .. } => {
                Self::with_reason("UNAVAILABLE", "HOST_UNREACHABLE", "Could not reach the server.")
            }
            DriverError::Tls(message) if looks_like_certificate_problem(message) => Self::certificate_untrusted(),
            DriverError::Tls(detail) => Self::with_reason(
                "UNAVAILABLE",
                "TLS_FAILED",
                format!("The encrypted connection could not be set up: {detail}"),
            ),
            other => Self::new("NATIVE_FAILURE", other.to_string()),
        }
    }
}

fn looks_like_certificate_problem(message: &str) -> bool {
    let message = message.to_lowercase();
    ["certificate", "trust", "self signed", "self-signed", "-9807", "-9808", "-67"]
        .iter()
        .any(|needle| message.contains(needle))
}
