use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};

pub type Result<T> = std::result::Result<T, Error>;

/// Every error carries a stable code. Interfaces translate the code; the
/// operating system's own message never leaves this machine.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not signed in")]
    Unauthorized,
    #[error("request rejected")]
    Forbidden,
    #[error("not found")]
    NotFound,
    #[error("invalid request")]
    Invalid(&'static str),
    #[error("pairing link is not valid")]
    PairingInvalid,
    #[error("too many attempts")]
    RateLimited,
    #[error("expected offset {0}")]
    Offset(u64),
    #[error("transfer is paused")]
    Paused,
    #[error("transfer was cancelled")]
    Cancelled,
    #[error("connection was interrupted")]
    Interrupted,
    #[error("not enough disk space")]
    NoSpace,
    #[error("checksum does not match")]
    Checksum,
    #[error("the file changed after it was shared")]
    Changed,
    #[error("requested range is not available")]
    Range(u64),
    #[error("destination is not allowed")]
    UnsafePath,
    #[error("no usable network")]
    NoNetwork,
    #[error("port is already in use")]
    PortInUse,
    #[error("certificate could not be loaded")]
    Certificate,
    #[error("there is no automatic certificate yet")]
    NoCertificate,
    #[error("the certificate has expired")]
    CertificateExpired,
    #[error("the certificate authority refused")]
    CertificateRefused,
    #[error("too many certificates were requested")]
    CertificateLimit,
    #[error("the name or token is not right")]
    NameRefused,
    #[error("already working on it")]
    Busy,
    #[error("no internet connection")]
    NoInternet,
    #[error("format is not supported")]
    Unsupported,
    #[error("file system error: {0}")]
    Io(#[from] std::io::Error),
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Error::Unauthorized => "unauthorized",
            Error::Forbidden => "forbidden",
            Error::NotFound => "not-found",
            Error::Invalid(_) => "invalid",
            Error::PairingInvalid => "pairing-invalid",
            Error::RateLimited => "rate-limited",
            Error::Offset(_) => "offset",
            Error::Paused => "paused",
            Error::Cancelled => "cancelled",
            Error::Interrupted => "interrupted",
            Error::NoSpace => "no-space",
            Error::Checksum => "checksum",
            Error::Changed => "changed",
            Error::Range(_) => "range",
            Error::UnsafePath => "unsafe-path",
            Error::NoNetwork => "no-network",
            Error::PortInUse => "port-in-use",
            Error::Certificate => "certificate",
            Error::NoCertificate => "no-certificate",
            Error::CertificateExpired => "certificate-expired",
            Error::CertificateRefused => "certificate-refused",
            Error::CertificateLimit => "certificate-limit",
            Error::NameRefused => "name-refused",
            Error::Busy => "busy",
            Error::NoInternet => "no-internet",
            Error::Unsupported => "unsupported",
            Error::Io(e) if e.kind() == std::io::ErrorKind::StorageFull => "no-space",
            Error::Io(e) if e.kind() == std::io::ErrorKind::PermissionDenied => "no-permission",
            Error::Io(_) => "disk",
        }
    }

    fn status(&self) -> StatusCode {
        match self {
            Error::Unauthorized => StatusCode::UNAUTHORIZED,
            Error::Forbidden | Error::UnsafePath => StatusCode::FORBIDDEN,
            Error::NotFound => StatusCode::NOT_FOUND,
            Error::Invalid(_) => StatusCode::BAD_REQUEST,
            Error::PairingInvalid | Error::Changed | Error::Cancelled => StatusCode::GONE,
            Error::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            Error::Offset(_) => StatusCode::CONFLICT,
            Error::Paused => StatusCode::LOCKED,
            Error::Interrupted => StatusCode::REQUEST_TIMEOUT,
            Error::NoSpace => StatusCode::INSUFFICIENT_STORAGE,
            Error::Checksum => StatusCode::UNPROCESSABLE_ENTITY,
            Error::Range(_) => StatusCode::RANGE_NOT_SATISFIABLE,
            Error::Unsupported => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Error::NoNetwork
            | Error::PortInUse
            | Error::Certificate
            | Error::NoCertificate
            | Error::CertificateExpired
            | Error::CertificateRefused
            | Error::CertificateLimit
            | Error::NameRefused
            | Error::Busy
            | Error::NoInternet
            | Error::Io(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let mut body = serde_json::json!({ "error": self.code() });
        if let Error::Offset(received) = self {
            body["received"] = received.into();
        }
        let mut response = (self.status(), Json(body)).into_response();
        if let Error::Range(size) = self
            && let Ok(value) = format!("bytes */{size}").parse()
        {
            response
                .headers_mut()
                .insert(axum::http::header::CONTENT_RANGE, value);
        }
        response
    }
}
