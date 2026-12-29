//! Deployment and audit use the same endpoint contract as the embedded OTP client.
//! Return no parser, path or driver details to diagnostics.
use postgres::{
    Client, Config, NoTls,
    config::{Host, SslMode},
};
use rustls::{
    AlertDescription, ClientConfig, NamedGroup, RootCertStore,
    client::{ClientSessionMemoryCache, ClientSessionStore, Resumption},
    crypto::aws_lc_rs::{default_provider, kx_group::X25519MLKEM768},
    pki_types::{CertificateDer, ServerName, pem::PemObject},
};
use std::{error::Error, ffi::OsStr, net::Ipv4Addr, path::PathBuf, sync::Arc, time::Duration};
use tokio_postgres_rustls::MakeRustlsConnect;

/// What an operator reads when a server does not have the only key exchange that they accept.
/// The client of the services has the same words.
pub const DISAGREED: &str = "PostgreSQL did not agree to the key exchange X25519MLKEM768 over TLS 1.3, and AIV_PG_KEY_EXCHANGE=hybrid accepts no other. In postgresql.conf set ssl_groups = 'X25519MLKEM768:X25519:prime256v1' and reload PostgreSQL. That needs PostgreSQL 18 and OpenSSL 3.5 or later. Or remove the variable. Then somebody who records this connection today can read it once a quantum computer exists.";
const VALUE: &str =
    "AIV_PG_KEY_EXCHANGE can only be hybrid. Correct the value or remove the variable.";
/// What a command says of a connection that works and that a quantum computer could open.
pub const CLASSICAL: &str = "The connection to PostgreSQL has a classical key exchange. Somebody who records it today can read it once a quantum computer exists. For a hybrid one set ssl_groups = 'X25519MLKEM768:X25519:prime256v1' in postgresql.conf and reload PostgreSQL. That needs PostgreSQL 18 and OpenSSL 3.5 or later. With AIV_PG_KEY_EXCHANGE=hybrid a command accepts no other.";

/// What the environment of a command says about a connection with TLS.
#[derive(Debug)]
pub struct Trust {
    ca: PathBuf,
    /// The operator accepts no key exchange that a quantum computer breaks.
    hybrid: bool,
}

impl Trust {
    /// Without an authority there is no TLS, and nothing else to say about it.
    pub fn from_env() -> Result<Option<Self>, &'static str> {
        let [ca, exchange] = ["AIV_PG_CA_FILE", "AIV_PG_KEY_EXCHANGE"].map(std::env::var_os);
        ca.map(|ca| Self::new(ca.into(), exchange.as_deref()))
            .transpose()
    }

    fn new(ca: PathBuf, exchange: Option<&OsStr>) -> Result<Self, &'static str> {
        match exchange {
            Some(value) if value != "hybrid" => Err(VALUE),
            _ => Ok(Self {
                ca,
                hybrid: exchange.is_some(),
            }),
        }
    }
}

struct Tls {
    connector: MakeRustlsConnect,
    /// It remembers which key exchange the server chose.
    chosen: Arc<ClientSessionMemoryCache>,
    server: ServerName<'static>,
    hybrid: bool,
}

pub struct Endpoint {
    pub config: Config,
    tls: Option<Tls>,
}

impl Endpoint {
    /// Connect, and say which key exchange the connection has. An error has words only if an
    /// operator can change something about that exchange.
    pub fn connect(&self) -> Result<(Client, &'static str), Option<&'static str>> {
        let Some(tls) = &self.tls else {
            let client = self.config.connect(NoTls).map_err(|_| None)?;
            return Ok((client, "none"));
        };
        let client = self
            .config
            .connect(tls.connector.clone())
            .map_err(|error| (tls.hybrid && disagreed(&error)).then_some(DISAGREED))?;
        Ok(match tls.chosen.kx_hint(&tls.server) {
            Some(NamedGroup::X25519MLKEM768) => (client, "X25519MLKEM768"),
            _ => (client, "classical"),
        })
    }
}

/// A server without TLS 1.3 or without the group says so in an alert. A wrong certificate is
/// found on this side, and a closed port is no fault of TLS.
fn disagreed(error: &postgres::Error) -> bool {
    let cause = error
        .source()
        .and_then(|e| e.downcast_ref::<std::io::Error>());
    let cause = cause
        .and_then(|e| e.get_ref())
        .and_then(|e| e.downcast_ref());
    matches!(
        cause,
        Some(rustls::Error::AlertReceived(
            AlertDescription::HandshakeFailure | AlertDescription::ProtocolVersion
        ))
    )
}

fn dns(name: &str) -> bool {
    name.len() <= 253
        && name
            .rsplit('.')
            .next()
            .is_some_and(|last| last.starts_with(|c: char| c.is_ascii_lowercase()))
        && name.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        })
}

fn tls(host: &str, trust: &Trust) -> Option<Tls> {
    if !trust.ca.is_absolute() || !trust.ca.is_file() {
        return None;
    }
    let pem = std::fs::read(&trust.ca).ok()?;
    let mut roots = RootCertStore::empty();
    for certificate in CertificateDer::pem_slice_iter(&pem) {
        roots.add(certificate.ok()?).ok()?;
    }
    if roots.is_empty() {
        return None;
    }
    // The hybrid key exchange comes first among the ones that rustls offers.
    let mut provider = default_provider();
    let newest = [&rustls::version::TLS13];
    let mut versions = rustls::DEFAULT_VERSIONS;
    if trust.hybrid {
        provider.kx_groups = vec![X25519MLKEM768];
        versions = &newest;
    }
    let mut config = ClientConfig::builder_with_provider(provider.into())
        .with_protocol_versions(versions)
        .ok()?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let chosen = Arc::new(ClientSessionMemoryCache::new(1));
    config.resumption = Resumption::store(chosen.clone());
    Some(Tls {
        connector: MakeRustlsConnect::new(config),
        chosen,
        server: ServerName::try_from(host.to_owned()).ok()?,
        hybrid: trust.hybrid,
    })
}

pub fn parse(url: &str, role: &str, admin: bool, trust: Option<&Trust>) -> Option<Endpoint> {
    let rest = url
        .strip_prefix("postgresql://")
        .or_else(|| url.strip_prefix("postgres://"))?;
    if url.contains(['?', '#']) {
        return None;
    }
    let (authority, _) = rest.split_once('/')?;
    let (_, address) = authority.split_once('@')?;
    let mut config = url.parse::<Config>().ok()?;
    let [Host::Tcp(host)] = config.get_hosts() else {
        return None;
    };
    if address.split(':').next()? != host
        || !config.get_hostaddrs().is_empty()
        || config.get_ports().contains(&0)
        || !matches!(config.get_user(),Some(user) if !user.is_empty() && (user != role) == admin)
        || config.get_dbname().is_none_or(str::is_empty)
    {
        return None;
    }
    let local = matches!(host.as_str(), "127.0.0.1" | "localhost");
    let tls = match trust {
        Some(trust) if dns(host) => {
            let tls = tls(host, trust)?;
            config.ssl_mode(SslMode::Require);
            Some(tls)
        }
        None if local => {
            config.ssl_mode(SslMode::Disable);
            None
        }
        _ => return None,
    };
    if local {
        // Keep the original DNS name for SNI but never resolve localhost.
        config.hostaddr(Ipv4Addr::LOCALHOST.into());
    }
    config.connect_timeout(Duration::from_secs(5));
    Some(Endpoint { config, tls })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_single_literal_loopback_can_omit_tls() {
        for host in ["localhost", "127.0.0.1"] {
            let url = format!("postgres://service:pw@{host}:5432/tasks");
            let Endpoint { config, tls } = parse(&url, "service", false, None).unwrap();
            assert!(tls.is_none());
            assert_eq!(config.get_ssl_mode(), SslMode::Disable);
            assert_eq!(config.get_hostaddrs(), &[Ipv4Addr::LOCALHOST]);
            assert!(parse(&url, "service", true, None).is_none());
            let relative = Trust::new("ca.pem".into(), None).unwrap();
            assert!(parse(&url, "service", false, Some(&relative)).is_none());
        }
        for suffix in [
            "db.test/tasks",
            "127.0.0.2/tasks",
            "localhost,db.test/tasks",
            "localhost:0/tasks",
            "local%68ost/tasks",
            "localhost/tasks?sslmode=disable",
            "localhost/tasks#extra",
        ] {
            let url = format!("postgresql://service:pw@{suffix}");
            assert!(parse(&url, "service", false, None).is_none(), "{suffix}");
        }
    }

    #[test]
    fn dns_and_ca_must_be_explicit_and_unambiguous() {
        for name in ["db", "a-1.db.test", "localhost"] {
            assert!(dns(name));
        }
        for name in [
            "db..test",
            "db.",
            "-db",
            "db-",
            "a_1",
            "localhost:123",
            "127.0.0.1",
            "::1",
        ] {
            assert!(!dns(name));
        }
        let file = tempfile::NamedTempFile::new().unwrap();
        for bytes in ["", "invalid PEM"] {
            std::fs::write(file.path(), bytes).unwrap();
            let trust = Trust::new(file.path().into(), None).unwrap();
            let url = "postgres://service@localhost/tasks";
            assert!(parse(url, "service", false, Some(&trust)).is_none());
        }
    }

    #[test]
    fn only_one_value_insists_and_both_clients_say_the_same() {
        let new = |value: Option<&str>| Trust::new("/ca.pem".into(), value.map(OsStr::new));
        assert!(!new(None).unwrap().hybrid);
        assert!(new(Some("hybrid")).unwrap().hybrid);
        for value in ["", "Hybrid", "hybrid ", "classical", "X25519"] {
            assert_eq!(new(Some(value)).unwrap_err(), VALUE);
        }
        for words in [DISAGREED, VALUE] {
            assert!(crate::CONNECT.contains(words), "{words}");
        }
    }
}
