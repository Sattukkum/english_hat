use std::{env, net::SocketAddr};

use axum::http::{header::ORIGIN, HeaderMap};

pub(crate) struct AllowedOrigins {
    primary: String,
    localhost: Option<String>,
}

impl AllowedOrigins {
    pub(crate) fn from_env(name: &str, addr: SocketAddr) -> Result<Self, env::VarError> {
        match env::var(name) {
            Ok(origin) => Ok(Self::new(addr, Some(origin))),
            Err(env::VarError::NotPresent) => Ok(Self::new(addr, None)),
            Err(error) => Err(error),
        }
    }

    pub(crate) fn new(addr: SocketAddr, configured: Option<String>) -> Self {
        let localhost = (configured.is_none() && addr.ip().is_loopback())
            .then(|| format!("http://localhost:{}", addr.port()));
        Self {
            primary: configured.unwrap_or_else(|| format!("http://{addr}")),
            localhost,
        }
    }

    pub(crate) fn allows(&self, headers: &HeaderMap) -> bool {
        headers.get(ORIGIN).is_some_and(|origin| {
            origin != "null"
                && (origin == self.primary.as_str()
                    || self.localhost.as_deref().is_some_and(|host| origin == host))
        })
    }
}
