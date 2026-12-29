//! Local synthetic fixtures. Only the process's stdin may change the source.
mod engine;
mod service;

use std::io::{self, BufRead, Write};
use tokio::{net::TcpListener, sync::mpsc};

fn port() -> Result<u16, &'static str> {
    let mut args = std::env::args().skip(1);
    let Some(arg) = args.next() else {
        return Ok(17322);
    };
    arg.strip_prefix("--port=")
        .and_then(|s| s.parse().ok())
        .filter(|_| args.next().is_none())
        .ok_or("expected --port=0..65535")
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port()?)).await?;
    let state = service::Source::new()?;
    let (tx, mut rx) = mpsc::channel(8);
    std::thread::spawn(move || {
        let mut stdin = io::stdin().lock();
        loop {
            let mut line = Vec::new();
            use std::io::Read;
            match stdin.by_ref().take(32769).read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => break,
                Ok(n) if n > 32768 => break,
                _ => {
                    if tx.blocking_send(line).is_err() {
                        break;
                    }
                }
            }
        }
    });
    println!(
        "{}",
        serde_json::json!({"listening":listener.local_addr()?.port()})
    );
    io::stdout().flush()?;
    let server = axum::serve(listener, service::router(state.clone()));
    tokio::select! {
        result = std::future::IntoFuture::into_future(server) => result?,
        result = async {
            while let Some(line) = rx.recv().await {
                let accepted = serde_json::from_slice(&line).ok().is_some_and(|cmd| state.control(cmd).is_ok());
                println!("{}", serde_json::json!({"accepted":accepted}));
                io::stdout().flush()?;
            }
            Ok::<_,io::Error>(())
        } => result?,
    }
    Ok(())
}
