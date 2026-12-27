//! Private, versioned messages between the two parts of the island app.
//! No addresses, file names, free-form actions or workbench credentials.
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::io::{self, BufRead, Read, Write};

pub const VERSION: u16 = 1;
pub const MAX_PACKET: u64 = 256 * 1024;
pub const READ_MS: u64 = 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    Ask,
    Reports,
}

impl Tool {
    pub const ALL: [Self; 2] = [Self::Ask, Self::Reports];

    pub fn index(self) -> usize {
        match self {
            Self::Ask => 0,
            Self::Reports => 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Card {
    pub id: String,
    pub title: String,
    pub site: String,
    pub version: u64,
    pub flags: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Catalog {
    Local,
    Online(Vec<Card>),
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    pub name: String,
    pub code: String,
    pub value: String,
    pub unit: String,
    pub reference: String,
    pub flag: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Detail {
    pub title: String,
    pub id: String,
    pub version: u64,
    pub origin: String,
    pub sample: String,
    pub at: String,
    pub rows: Vec<Finding>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Show {
        tool: Tool,
        request: u64,
        reduced: bool,
    },
    Catalog {
        window: u64,
        generation: u64,
        catalog: Catalog,
    },
    Result {
        window: u64,
        generation: u64,
        ticket: u64,
        report: Option<Detail>,
        expires: u64,
    },
    Dismiss {
        tool: Tool,
        window: u64,
    },
    // A braced variant makes serde validate that the tagged payload
    // contains exactly zero fields. A unit variant silently eats extras.
    Quit {},
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Backend {
    Gpu,
    Software,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Signal {
    Ready {
        version: u16,
    },
    Opened {
        tool: Tool,
        request: u64,
        window: u64,
        handle: usize,
        backend: Backend,
    },
    Closed {
        tool: Tool,
        window: u64,
    },
    Read {
        window: u64,
        generation: u64,
        ticket: u64,
        slot: usize,
    },
    Cancel {
        window: u64,
        ticket: u64,
    },
}

pub fn receive<T: DeserializeOwned>(input: &mut impl BufRead) -> io::Result<Option<T>> {
    let mut bytes = Vec::new();
    let n = input.take(MAX_PACKET + 1).read_until(b'\n', &mut bytes)?;
    if n == 0 {
        return Ok(None);
    }
    if n as u64 > MAX_PACKET || bytes.last() != Some(&b'\n') {
        return Err(io::ErrorKind::InvalidData.into());
    }
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|_| io::ErrorKind::InvalidData.into())
}
pub fn send(out: &mut impl Write, message: &impl Serialize) -> io::Result<()> {
    let mut bytes = serde_json::to_vec(message)?;
    bytes.push(b'\n');
    if bytes.len() as u64 > MAX_PACKET {
        return Err(io::ErrorKind::InvalidData.into());
    }
    out.write_all(&bytes)?;
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_unknown_commands_unterminated_and_oversized_frames() {
        let mut bad = &b"{\"op\":\"quit\",\"scope\":\"other\"}\n"[..];
        assert!(receive::<Command>(&mut bad).is_err());
        let mut extra = &b"{\"op\":\"ready\",\"version\":1,\"payload\":1}\n"[..];
        assert!(receive::<Signal>(&mut extra).is_err());
        let mut bad = &b"{\"op\":\"quit\"}"[..];
        assert!(receive::<Command>(&mut bad).is_err());
        let too_long = vec![b' '; MAX_PACKET as usize + 8];
        assert!(receive::<Signal>(&mut too_long.as_slice()).is_err());
    }
    #[test]
    fn unicode_and_newlines_are_framed_once() {
        let mut buf = Vec::new();
        send(
            &mut buf,
            &Command::Catalog {
                window: 1,
                generation: 2,
                catalog: Catalog::Online(vec![Card {
                    id: "L01".into(),
                    title: "项目\n演示".into(),
                    flags: 0,
                    version: 3,
                    site: "一院区".into(),
                }]),
            },
        )
        .unwrap();
        send(&mut buf, &Command::Quit {}).unwrap();
        let mut stream = buf.as_slice();
        assert!(matches!(
            receive::<Command>(&mut stream),
            Ok(Some(Command::Catalog { window: 1, .. }))
        ));
        assert!(matches!(
            receive::<Command>(&mut stream),
            Ok(Some(Command::Quit {}))
        ));
        assert!(receive::<Command>(&mut stream).unwrap().is_none());
    }
}
