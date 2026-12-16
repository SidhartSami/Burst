use std::{
    net::{IpAddr, SocketAddr},
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

use parking_lot::RwLock;
use std::{
    collections::HashMap,
    pin::Pin,
    sync::{atomic::AtomicU64, Arc},
    task::{Context as TaskContext, Poll},
};
use tokio::io::{AsyncRead, ReadBuf};
use tokio::net::{TcpSocket, TcpStream};

use anyhow::Context;

#[derive(Debug, Clone)]
pub(crate) struct SocksProxyConfig {
    pub host: String,
    pub port: u16,
    pub username_password: Option<(String, String)>,
}

impl SocksProxyConfig {
    pub fn parse(url: &str) -> anyhow::Result<Self> {
        let url = ::url::Url::parse(url).context("invalid proxy URL")?;
        if url.scheme() != "socks5" {
            anyhow::bail!("proxy URL should have socks5 scheme");
        }
        let host = url.host_str().context("missing host")?;
        let port = url.port().context("missing port")?;
        let up = url
            .password()
            .map(|p| (url.username().to_owned(), p.to_owned()));
        Ok(Self {
            host: host.to_owned(),
            port,
            username_password: up,
        })
    }

    async fn connect(
        &self,
        addr: SocketAddr,
    ) -> anyhow::Result<(
        impl tokio::io::AsyncRead + Unpin,
        impl tokio::io::AsyncWrite + Unpin,
    )> {
        let proxy_addr = (self.host.as_str(), self.port);

        let stream = if let Some((username, password)) = self.username_password.as_ref() {
            tokio_socks::tcp::Socks5Stream::connect_with_password(
                proxy_addr,
                addr,
                username.as_str(),
                password.as_str(),
            )
            .await
            .context("error connecting to proxy")?
        } else {
            tokio_socks::tcp::Socks5Stream::connect(proxy_addr, addr)
                .await
                .context("error connecting to proxy")?
        };

        Ok(tokio::io::split(stream))
    }
}

#[derive(Debug, Default)]
pub(crate) struct StreamConnector {
    proxy_config: Option<SocksProxyConfig>,
    local_ips: RwLock<Vec<IpAddr>>,
    next_ip: AtomicUsize,
    received: RwLock<HashMap<IpAddr, Arc<AtomicU64>>>,
}

impl From<Option<SocksProxyConfig>> for StreamConnector {
    fn from(proxy_config: Option<SocksProxyConfig>) -> Self {
        Self {
            proxy_config,
            ..Default::default()
        }
    }
}

impl StreamConnector {
    pub fn with_local_ips(&self, ips: Vec<IpAddr>) -> Self {
        Self {
            proxy_config: self.proxy_config.clone(),
            local_ips: RwLock::new(ips),
            ..Default::default()
        }
    }

    pub fn set_local_ips(&self, ips: Vec<IpAddr>) {
        *self.local_ips.write() = ips;
    }

    pub fn received_bytes(&self) -> HashMap<IpAddr, u64> {
        self.received
            .read()
            .iter()
            .map(|(&ip, count)| (ip, count.load(Ordering::Relaxed)))
            .collect()
    }

    async fn connect_tcp(&self, peer: SocketAddr) -> anyhow::Result<TcpStream> {
        let ips = self.local_ips.read().clone();
        if ips.is_empty() {
            return Ok(TcpStream::connect(peer).await?);
        }
        let candidates: Vec<_> = ips
            .into_iter()
            .filter(|ip| ip.is_ipv4() == peer.is_ipv4())
            .collect();
        let start = self.next_ip.fetch_add(1, Ordering::Relaxed);
        let budget = Duration::from_secs_f64(8.0 / candidates.len().max(1) as f64);
        let mut last_error = None;
        for offset in 0..candidates.len() {
            let source = candidates[start.wrapping_add(offset) % candidates.len()];
            let attempt = async {
                let socket = if peer.is_ipv4() {
                    TcpSocket::new_v4()?
                } else {
                    TcpSocket::new_v6()?
                };
                socket.bind(SocketAddr::new(source, 0))?;
                socket.connect(peer).await
            };
            match tokio::time::timeout(budget, attempt).await {
                Ok(Ok(stream)) => return Ok(stream),
                Ok(Err(error)) => last_error = Some(error),
                Err(error) => last_error = Some(error.into()),
            }
        }
        anyhow::bail!("No selected interface could connect to {peer}: {last_error:?}")
    }

    pub async fn connect(
        &self,
        addr: SocketAddr,
    ) -> anyhow::Result<(
        Box<dyn tokio::io::AsyncRead + Send + Unpin>,
        Box<dyn tokio::io::AsyncWrite + Send + Unpin>,
    )> {
        if let Some(proxy) = self.proxy_config.as_ref() {
            let (r, w) = proxy.connect(addr).await?;
            return Ok((Box::new(r), Box::new(w)));
        }

        let stream = self.connect_tcp(addr).await.context("error connecting")?;
        let local = stream.local_addr()?.ip();
        let received = self.received.write().entry(local).or_default().clone();
        let (reader, writer) = stream.into_split();
        Ok((
            Box::new(CountingReader { reader, received }),
            Box::new(writer),
        ))
    }
}

struct CountingReader {
    reader: tokio::net::tcp::OwnedReadHalf,
    received: Arc<AtomicU64>,
}

impl AsyncRead for CountingReader {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut TaskContext<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let before = buffer.filled().len();
        let poll = Pin::new(&mut self.reader).poll_read(cx, buffer);
        self.received
            .fetch_add((buffer.filled().len() - before) as u64, Ordering::Relaxed);
        poll
    }
}
