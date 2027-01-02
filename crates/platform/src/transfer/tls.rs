use std::{cell::Cell, fmt, io::Read, io::Write, sync::Arc};

use rustls::{
    AlertDescription, ClientConfig, ClientConnection, NamedGroup, PeerMisbehaved, StreamOwned,
    crypto::{CryptoProvider, aws_lc_rs},
    pki_types::ServerName,
};
use ureq::{
    Error,
    unversioned::transport::{
        Buffers, ConnectionDetails, Connector, Either, LazyBuffers, NextTimeout, Transport, TransportAdapter,
    },
};

use super::{Exchange, Policy};

pub(super) enum Roots {
    System,
    #[cfg(any(test, feature = "testing"))]
    Only(Vec<u8>),
}

const SHOOK_HANDS: &str = "the handshake went through";

thread_local! {
    static AGREED: Cell<Option<NamedGroup>> = const { Cell::new(None) };
}

pub(super) fn forget_exchange() {
    AGREED.set(None);
}

pub(super) fn exchange() -> Option<Exchange> {
    AGREED.get().map(|group| match group {
        NamedGroup::X25519MLKEM768 => Exchange::PostQuantum,
        _ => Exchange::Classical,
    })
}

pub(super) enum Refusal {
    Certain,
    Perhaps,
}

pub(super) fn refusal(e: &Error) -> Option<Refusal> {
    let e = match e {
        Error::Rustls(e) => e,
        Error::Io(e) => e.get_ref()?.downcast_ref::<rustls::Error>()?,
        _ => return None,
    };
    match e {
        rustls::Error::PeerIncompatible(_)
        | rustls::Error::AlertReceived(AlertDescription::ProtocolVersion)
        | rustls::Error::PeerMisbehaved(PeerMisbehaved::IllegalHelloRetryRequestWithUnofferedNamedGroup) => {
            Some(Refusal::Certain)
        }
        rustls::Error::AlertReceived(AlertDescription::HandshakeFailure | AlertDescription::InsufficientSecurity) => {
            Some(Refusal::Perhaps)
        }
        _ => None,
    }
}

pub(super) fn shook_hands(e: &Error) -> bool {
    matches!(e, Error::Tls(SHOOK_HANDS))
}

pub(super) struct TlsConnector {
    config: Arc<ClientConfig>,
    probe: bool,
}

impl TlsConnector {
    pub(super) fn new(policy: Policy, roots: &Roots) -> Result<TlsConnector, rustls::Error> {
        let mut provider = aws_lc_rs::default_provider();
        provider.kx_groups = match policy {
            Policy::PostQuantum => vec![aws_lc_rs::kx_group::X25519MLKEM768],
            Policy::AllowClassical => vec![aws_lc_rs::kx_group::X25519MLKEM768, aws_lc_rs::kx_group::X25519],
        };
        Ok(TlsConnector { config: config(provider, roots)?, probe: false })
    }

    pub(super) fn probe(roots: &Roots) -> Result<TlsConnector, rustls::Error> {
        let mut provider = aws_lc_rs::default_provider();
        provider.kx_groups = vec![aws_lc_rs::kx_group::X25519];
        Ok(TlsConnector { config: config(provider, roots)?, probe: true })
    }
}

fn config(provider: CryptoProvider, roots: &Roots) -> Result<Arc<ClientConfig>, rustls::Error> {
    let provider = Arc::new(provider);
    let builder =
        ClientConfig::builder_with_provider(provider.clone()).with_protocol_versions(&[&rustls::version::TLS13])?;
    let builder = match roots {
        Roots::System => builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(rustls_platform_verifier::Verifier::new(provider)?)),
        #[cfg(any(test, feature = "testing"))]
        Roots::Only(certificate) => {
            let mut store = rustls::RootCertStore::empty();
            store.add(certificate.clone().into())?;
            builder.with_root_certificates(store)
        }
    };
    Ok(Arc::new(builder.with_no_client_auth()))
}

impl<In: Transport> Connector<In> for TlsConnector {
    type Out = Either<In, Sealed>;

    fn connect(&self, details: &ConnectionDetails, chained: Option<In>) -> Result<Option<Self::Out>, Error> {
        let Some(transport) = chained else { return Ok(None) };
        if !details.needs_tls() {
            return Ok(Some(Either::A(transport)));
        }
        let host = details.uri.host().unwrap_or_default().trim_matches(['[', ']']);
        let name = ServerName::try_from(host).map_err(|_| Error::Tls("the name of the server is not valid"))?;
        let conn = ClientConnection::new(self.config.clone(), name.to_owned())?;
        let mut stream = StreamOwned { conn, sock: TransportAdapter::new(transport.boxed()) };
        if self.probe {
            stream.sock.set_timeout(details.timeout);
            while stream.conn.is_handshaking() {
                stream.conn.complete_io(&mut stream.sock)?;
            }
            return Err(Error::Tls(SHOOK_HANDS));
        }
        let buffers = LazyBuffers::new(details.config.input_buffer_size(), details.config.output_buffer_size());
        Ok(Some(Either::B(Sealed { buffers, stream })))
    }
}

impl fmt::Debug for TlsConnector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TlsConnector")
    }
}

pub(super) struct Sealed {
    buffers: LazyBuffers,
    stream: StreamOwned<ClientConnection, TransportAdapter>,
}

impl Sealed {
    fn note_exchange(&self) {
        AGREED.set(self.stream.conn.negotiated_key_exchange_group().map(|group| group.name()));
    }
}

impl Transport for Sealed {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), Error> {
        self.stream.sock.set_timeout(timeout);
        self.stream.write_all(&self.buffers.output()[..amount])?;
        Ok(())
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, Error> {
        self.stream.sock.set_timeout(timeout);
        let amount = self.stream.read(self.buffers.input_append_buf())?;
        self.buffers.input_appended(amount);
        self.note_exchange();
        Ok(amount > 0)
    }

    fn is_open(&mut self) -> bool {
        self.stream.sock.get_mut().is_open()
    }

    fn is_tls(&self) -> bool {
        true
    }
}

impl fmt::Debug for Sealed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Sealed")
    }
}
