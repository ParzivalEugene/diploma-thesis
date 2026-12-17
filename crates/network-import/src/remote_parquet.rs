use std::fmt::Write as _;

use parqour::{ByteRange, FooterRequest, Open, ParquetError, ParquetFile};
use thiserror::Error;
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const MAX_RESPONSE_BYTES: u64 = 128 * 1024 * 1024;
const INITIAL_TAIL_HINT: u64 = 64 * 1024;
const MAX_REDIRECT_HOPS: usize = 8;

/// Ошибка удалённого чтения Parquet по HTTP Range-запросам.
#[derive(Debug, Error)]
pub enum RemoteParquetError {
    #[error("ошибка HTTP-запроса: {0}")]
    Http(String),
    #[error("неожиданный HTTP-статус {status} при запросе {url}")]
    UnexpectedStatus { status: u16, url: String },
    #[error("сервер не вернул заголовок Content-Range с полным размером файла")]
    MissingContentRange,
    #[error("получено {actual} байт вместо ожидаемых {expected}")]
    LengthMismatch { expected: usize, actual: usize },
    #[error("слишком много HTTP-перенаправлений для {0}")]
    TooManyRedirects(String),
    #[error("ошибка разбора Parquet: {0}")]
    Parquet(#[from] ParquetError),
}

/// Клиент для чтения отдельных диапазонов байтов удалённого Parquet-файла без полной загрузки.
pub struct RemoteParquet {
    agent: Agent,
    resolved_url: String,
    file_len: u64,
    parquet: ParquetFile,
}

impl RemoteParquet {
    /// Разрешает перенаправления, узнаёт размер файла через `Range: bytes=0-0`
    /// и читает только метаданные footer Parquet.
    pub fn open(url: &str) -> Result<Self, RemoteParquetError> {
        let agent = build_http_agent();
        let (resolved_url, file_len) = probe_url_and_length(&agent, url)?;
        let tail_range = ParquetFile::tail_range(file_len, INITIAL_TAIL_HINT);
        let tail_bytes = fetch_range_with_agent(&agent, &resolved_url, tail_range)?;
        let parquet = match ParquetFile::open(&tail_bytes, file_len)? {
            Open::Ready(file) => file,
            Open::NeedFooter(request) => finish_footer(&agent, &resolved_url, request)?,
        };
        Ok(Self {
            agent,
            resolved_url,
            file_len,
            parquet,
        })
    }

    pub fn file(&self) -> &ParquetFile {
        &self.parquet
    }

    pub fn file_len(&self) -> u64 {
        self.file_len
    }

    pub fn resolved_url(&self) -> &str {
        &self.resolved_url
    }

    pub fn fetch_range(&self, range: ByteRange) -> Result<Vec<u8>, RemoteParquetError> {
        fetch_range_with_agent(&self.agent, &self.resolved_url, range)
    }

    /// Загружает набор диапазонов байтов параллельно через несколько HTTP-потоков.
    pub fn fetch_ranges_parallel(
        &self,
        ranges: &[ByteRange],
        worker_count: usize,
    ) -> Result<Vec<Vec<u8>>, RemoteParquetError> {
        if ranges.is_empty() {
            return Ok(Vec::new());
        }
        let workers = worker_count.clamp(1, ranges.len());
        let chunk_size = ranges.len().div_ceil(workers);
        let resolved_url = &self.resolved_url;

        let mut results: Vec<Result<Vec<Vec<u8>>, RemoteParquetError>> =
            Vec::with_capacity(workers);
        std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(workers);
            for chunk in ranges.chunks(chunk_size) {
                let handle = scope.spawn(move || {
                    let agent = build_http_agent();
                    let mut out = Vec::with_capacity(chunk.len());
                    for &range in chunk {
                        out.push(fetch_range_with_agent(&agent, resolved_url, range)?);
                    }
                    Ok(out)
                });
                handles.push(handle);
            }
            for handle in handles {
                let part = handle.join().map_err(|_| {
                    RemoteParquetError::Http("паника рабочего потока HTTP Range".to_owned())
                })?;
                results.push(part);
            }
            Ok::<(), RemoteParquetError>(())
        })?;

        let mut flattened = Vec::with_capacity(ranges.len());
        for part in results {
            flattened.extend(part?);
        }
        Ok(flattened)
    }
}

fn build_http_agent() -> Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    Agent::config_builder()
        .tls_config(tls)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .build()
        .new_agent()
}

fn probe_url_and_length(
    agent: &Agent,
    initial_url: &str,
) -> Result<(String, u64), RemoteParquetError> {
    let mut current = initial_url.to_owned();
    for _ in 0..MAX_REDIRECT_HOPS {
        let response = agent
            .get(&current)
            .header("Range", "bytes=0-0")
            .call()
            .map_err(|err| RemoteParquetError::Http(err.to_string()))?;
        let status = response.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let location = response
                .headers()
                .get("location")
                .and_then(|val| val.to_str().ok())
                .ok_or_else(|| RemoteParquetError::UnexpectedStatus {
                    status,
                    url: current.clone(),
                })?;
            location.clone_into(&mut current);
            continue;
        }
        if status != 206 {
            return Err(RemoteParquetError::UnexpectedStatus {
                status,
                url: current,
            });
        }
        let content_range = response
            .headers()
            .get("content-range")
            .and_then(|val| val.to_str().ok())
            .ok_or(RemoteParquetError::MissingContentRange)?;
        let total_len = parse_total_length_from_content_range(content_range)
            .ok_or(RemoteParquetError::MissingContentRange)?;
        return Ok((current, total_len));
    }
    Err(RemoteParquetError::TooManyRedirects(initial_url.to_owned()))
}

fn parse_total_length_from_content_range(header: &str) -> Option<u64> {
    let (_, total_part) = header.rsplit_once('/')?;
    total_part.trim().parse::<u64>().ok()
}

fn finish_footer(
    agent: &Agent,
    url: &str,
    request: FooterRequest,
) -> Result<ParquetFile, RemoteParquetError> {
    let footer_bytes = fetch_range_with_agent(agent, url, request.range())?;
    Ok(request.finish(&footer_bytes)?)
}

fn fetch_range_with_agent(
    agent: &Agent,
    url: &str,
    range: ByteRange,
) -> Result<Vec<u8>, RemoteParquetError> {
    let expected = usize::try_from(range.len())
        .map_err(|_| RemoteParquetError::Http("диапазон превышает usize".to_owned()))?;
    if expected == 0 {
        return Ok(Vec::new());
    }
    let end_inclusive = range.end() - 1;
    let mut range_header = String::with_capacity(32);
    let _ = write!(range_header, "bytes={}-{end_inclusive}", range.start());

    let mut last_error = None;
    for _ in 0..3 {
        let call_result = agent.get(url).header("Range", &range_header).call();
        match call_result {
            Ok(response) => {
                let status = response.status().as_u16();
                if status != 206 && status != 200 {
                    last_error = Some(RemoteParquetError::UnexpectedStatus {
                        status,
                        url: url.to_owned(),
                    });
                    continue;
                }
                match response
                    .into_body()
                    .with_config()
                    .limit(MAX_RESPONSE_BYTES)
                    .read_to_vec()
                {
                    Ok(bytes) => {
                        if bytes.len() != expected {
                            return Err(RemoteParquetError::LengthMismatch {
                                expected,
                                actual: bytes.len(),
                            });
                        }
                        return Ok(bytes);
                    }
                    Err(err) => {
                        last_error = Some(RemoteParquetError::Http(err.to_string()));
                    }
                }
            }
            Err(err) => {
                last_error = Some(RemoteParquetError::Http(err.to_string()));
            }
        }
    }
    Err(last_error
        .unwrap_or_else(|| RemoteParquetError::Http("неизвестная ошибка HTTP".to_owned())))
}
