//! Deployment and audit use the same endpoint contract as the embedded OTP client.
//! Return no parser, path or driver details to diagnostics.
use postgres::{
    Config,
    config::{Host, SslMode},
};
use rustls::{
    ClientConfig, RootCertStore,
    pki_types::{CertificateDer, pem::PemObject},
};
use std::{net::Ipv4Addr, path::Path, time::Duration};
use tokio_postgres_rustls::MakeRustlsConnect;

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

fn tls(ca: &Path) -> Option<MakeRustlsConnect> {
    if !ca.is_absolute() || !ca.is_file() {
        return None;
    }
    let pem = std::fs::read(ca).ok()?;
    let mut roots = RootCertStore::empty();
    for certificate in CertificateDer::pem_slice_iter(&pem) {
        roots.add(certificate.ok()?).ok()?;
    }
    if roots.is_empty() {
        return None;
    }
    let provider = rustls::crypto::aws_lc_rs::default_provider();
    let config = ClientConfig::builder_with_provider(provider.into())
        .with_safe_default_protocol_versions()
        .ok()?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Some(MakeRustlsConnect::new(config))
}

pub fn parse(
    url: &str,
    role: &str,
    admin: bool,
    ca: Option<&Path>,
) -> Option<(Config, Option<MakeRustlsConnect>)> {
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
    let tls = match ca {
        Some(path) if dns(host) => {
            config.ssl_mode(SslMode::Require);
            Some(tls(path)?)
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
    Some((config, tls))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_single_literal_loopback_can_omit_tls() {
        for host in ["localhost", "127.0.0.1"] {
            let url = format!("postgres://service:pw@{host}:5432/tasks");
            let (options, connector) = parse(&url, "service", false, None).unwrap();
            assert!(connector.is_none());
            assert_eq!(options.get_ssl_mode(), SslMode::Disable);
            assert_eq!(options.get_hostaddrs(), &[Ipv4Addr::LOCALHOST]);
            assert!(parse(&url, "service", true, None).is_none());
            assert!(parse(&url, "service", false, Some(Path::new("ca.pem"))).is_none());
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
            assert!(
                parse(
                    "postgres://service@localhost/tasks",
                    "service",
                    false,
                    Some(file.path())
                )
                .is_none()
            );
        }
    }
}
