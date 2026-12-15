//! Minimal DX-cluster compatible telnet server publishing spots.

use crate::spots::Spot;
use crossbeam_channel::Receiver;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

pub fn start(port: u16, spotter: String, rx: Receiver<Spot>) -> std::io::Result<()> {
    let listener = TcpListener::bind(("0.0.0.0", port))?;
    let clients: Arc<Mutex<Vec<TcpStream>>> = Arc::new(Mutex::new(Vec::new()));
    {
        let clients = clients.clone();
        let spotter = spotter.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let clients = clients.clone();
                let spotter = spotter.clone();
                std::thread::spawn(move || handle_client(stream, clients, spotter));
            }
        });
    }
    std::thread::spawn(move || {
        for spot in rx {
            let line = format!("{}\r\n", spot.cluster_line(&spotter));
            let mut cl = clients.lock().unwrap();
            cl.retain_mut(|s| s.write_all(line.as_bytes()).is_ok());
        }
    });
    Ok(())
}

fn handle_client(mut stream: TcpStream, clients: Arc<Mutex<Vec<TcpStream>>>, spotter: String) {
    let _ = stream.write_all(b"Please enter your callsign: ");
    let mut buf = [0u8; 256];
    // Wait for a login line, then register the client.
    let mut got = String::new();
    while !got.contains('\n') && !got.contains('\r') {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => return,
            Ok(n) => got.push_str(&String::from_utf8_lossy(&buf[..n])),
        }
        if got.len() > 64 {
            break;
        }
    }
    let call = got.trim().to_uppercase();
    let _ = stream.write_all(
        format!("Hello {call}, this is {spotter} (Linux CW skimmer)\r\n{call} de {spotter} >\r\n")
            .as_bytes(),
    );
    if let Ok(s) = stream.try_clone() {
        clients.lock().unwrap().push(s);
    }
    // Swallow further input (commands are ignored) until disconnect.
    while let Ok(n) = stream.read(&mut buf) {
        if n == 0 {
            break;
        }
    }
}
