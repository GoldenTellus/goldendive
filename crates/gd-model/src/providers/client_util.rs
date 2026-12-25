use crate::secret::{redact_text, SecretSource, SecretString};
use crate::transport::TransportError;

use super::endpoint::ProviderEndpoint;

pub(crate) fn resolve_secret(
    endpoint: &ProviderEndpoint,
    secrets: &dyn SecretSource,
) -> Result<SecretString, TransportError> {
    for name in endpoint.api_key_env_names() {
        if let Some(value) = secrets.get(&name) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Ok(SecretString::new(trimmed));
            }
        }
    }
    Err(endpoint.missing_secret_error())
}

pub(crate) fn sanitize_error(error: TransportError, secret: &SecretString) -> TransportError {
    let secrets = [secret.expose()];
    match error {
        TransportError::Stream(message) => TransportError::Stream(redact_text(&message, &secrets)),
        TransportError::InvalidResponse(message) => {
            TransportError::InvalidResponse(redact_text(&message, &secrets))
        }
        TransportError::Http(message) => TransportError::Http(redact_text(&message, &secrets)),
        TransportError::Network(message) => {
            TransportError::Network(redact_text(&message, &secrets))
        }
        TransportError::InvalidRequest(message) => {
            TransportError::InvalidRequest(redact_text(&message, &secrets))
        }
        TransportError::InvalidUrl(message) => {
            TransportError::InvalidUrl(redact_text(&message, &secrets))
        }
        TransportError::WebSocket(message) => {
            TransportError::WebSocket(redact_text(&message, &secrets))
        }
        other => other,
    }
}
